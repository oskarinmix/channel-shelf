//! Tags on channels and videos.

use super::{
    changed, normalized_name, prune_channel, prune_unfollowed, require_channel, require_row,
};
use crate::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, HashSet};

impl Store {
    /// Every tag, ordered by name (ignoring case and accents), with its uses.
    pub fn tags(&self) -> Result<Vec<Tag>> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT t.id, t.name,
                    (SELECT COUNT(*) FROM channel_tags WHERE tag_id=t.id),
                    (SELECT COUNT(*) FROM video_tags WHERE tag_id=t.id)
             FROM tags t ORDER BY t.name_key",
        )?;
        Ok(statement
            .query_map([], |row| {
                Ok(Tag {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    channels: row.get(2)?,
                    videos: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Gives the target exactly these tags, creating the missing ones. A tag that
    /// nothing uses any more disappears.
    pub fn set_tags(&self, target: &TagTarget, names: &[String]) -> Result<()> {
        self.write(|connection| {
            let channel = require_target(connection, target)?;
            let removed = match target {
                TagTarget::Channel(id) => {
                    connection.execute("DELETE FROM channel_tags WHERE channel_id=?1", [id])?
                }
                TagTarget::Video(id) => {
                    connection.execute("DELETE FROM video_tags WHERE video_id=?1", [id])?
                }
            };
            let mut keys = HashSet::new();
            for name in names {
                let (name, key) = match normalized_tag_name(name) {
                    Ok(name) => name,
                    Err(Error::EmptyName) => continue,
                    Err(error) => return Err(error),
                };
                if !keys.contains(&key) {
                    link_tag(connection, target, &name, &key)?;
                    keys.insert(key);
                }
            }
            if let Some(channel) = channel
                && removed > 0
                && keys.is_empty()
            {
                prune_channel(connection, &channel)?;
            }
            prune_tags(connection)
        })
    }

    /// `Error::Duplicate` when another tag already has that name.
    pub fn rename_tag(&self, tag: i64, name: &str) -> Result<()> {
        self.write(|connection| {
            require_row(connection, "SELECT 1 FROM tags WHERE id=?1", tag)?;
            let (name, key) = normalized_tag_name(name)?;
            connection.execute(
                "UPDATE tags SET name=?2, name_key=?3 WHERE id=?1",
                params![tag, name, key],
            )?;
            Ok(())
        })
    }

    pub fn delete_tag(&self, tag: i64) -> Result<()> {
        self.write(|connection| {
            changed(connection.execute("DELETE FROM tags WHERE id=?1", [tag])?)?;
            prune_unfollowed(connection)
        })
    }
}

const CHANNEL_TAGS: &str = "SELECT ct.channel_id, t.name FROM channel_tags ct
    JOIN tags t ON t.id=ct.tag_id ORDER BY t.name_key";
const VIDEO_TAGS: &str = "SELECT vt.video_id, t.name FROM video_tags vt
    JOIN tags t ON t.id=vt.tag_id ORDER BY t.name_key";

/// Fills in `tags` and `channel_tags`.
pub(super) fn attach_to_videos(connection: &Connection, videos: &mut [Video]) -> Result<()> {
    if videos.is_empty() {
        return Ok(());
    }
    let channel_tags = tags_by_item(connection, CHANNEL_TAGS)?;
    let video_tags = tags_by_item(connection, VIDEO_TAGS)?;
    for video in videos {
        video.tags = video_tags.get(&video.id).cloned().unwrap_or_default();
        video.channel_tags = channel_tags
            .get(&video.channel_id)
            .cloned()
            .unwrap_or_default();
    }
    Ok(())
}

/// Fills in `tags`.
pub(super) fn attach_to_channels(connection: &Connection, channels: &mut [Channel]) -> Result<()> {
    if channels.is_empty() {
        return Ok(());
    }
    let channel_tags = tags_by_item(connection, CHANNEL_TAGS)?;
    for channel in channels {
        channel.tags = channel_tags.get(&channel.id).cloned().unwrap_or_default();
    }
    Ok(())
}

fn tags_by_item(connection: &Connection, sql: &str) -> Result<HashMap<String, Vec<String>>> {
    let mut statement = connection.prepare_cached(sql)?;
    let mut rows = statement.query([])?;
    let mut by_item: HashMap<String, Vec<String>> = HashMap::new();
    while let Some(row) = rows.next()? {
        by_item.entry(row.get(0)?).or_default().push(row.get(1)?);
    }
    Ok(by_item)
}

/// Puts one more tag on the target, creating the tag when needed. Returns whether
/// the target did not have it. The target must exist.
pub(crate) fn add_tag(connection: &Connection, target: &TagTarget, name: &str) -> Result<bool> {
    require_target(connection, target)?;
    let (name, key) = normalized_tag_name(name)?;
    link_tag(connection, target, &name, &key)
}

fn require_target(connection: &Connection, target: &TagTarget) -> Result<Option<String>> {
    match target {
        TagTarget::Channel(id) => {
            require_channel(connection, id)?;
            Ok(None)
        }
        TagTarget::Video(id) => {
            let channel = connection
                .query_row("SELECT channel_id FROM videos WHERE id=?1", [id], |row| {
                    row.get(0)
                })
                .optional()?
                .ok_or(Error::NotFound)?;
            Ok(Some(channel))
        }
    }
}

fn normalized_tag_name(name: &str) -> Result<(String, String)> {
    let (mut name, mut key) = normalized_name(
        name.trim_start_matches(|c: char| c == '#' || c.is_whitespace() || c.is_control()),
    )?;
    if let Some((end, _)) = name.char_indices().nth(50) {
        name = name[..end].trim_end().to_owned();
        key = feed::fold(&name);
    }
    Ok((name, key))
}

fn link_tag(connection: &Connection, target: &TagTarget, name: &str, key: &str) -> Result<bool> {
    connection
        .prepare_cached(
            "INSERT INTO tags (name, name_key) SELECT ?1, ?2
             WHERE NOT EXISTS (SELECT 1 FROM tags WHERE name_key=?2)",
        )?
        .execute(params![name, key])?;
    let (sql, id) = match target {
        TagTarget::Channel(id) => (
            "INSERT INTO channel_tags (channel_id, tag_id)
             SELECT ?1, id FROM tags WHERE name_key=?2 ON CONFLICT(channel_id, tag_id) DO NOTHING",
            id,
        ),
        TagTarget::Video(id) => (
            "INSERT INTO video_tags (video_id, tag_id)
             SELECT ?1, id FROM tags WHERE name_key=?2 ON CONFLICT(video_id, tag_id) DO NOTHING",
            id,
        ),
    };
    Ok(connection.prepare_cached(sql)?.execute(params![id, key])? > 0)
}

/// Deletes the tags nothing uses. For after a delete that cascades into them.
pub(super) fn prune_tags(connection: &Connection) -> Result<()> {
    connection.execute(
        "DELETE FROM tags
         WHERE NOT EXISTS (SELECT 1 FROM channel_tags WHERE tag_id=tags.id)
           AND NOT EXISTS (SELECT 1 FROM video_tags WHERE tag_id=tags.id)",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Origin;

    const CHANNEL: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";
    const FIRST: &str = "00000000001";
    const SECOND: &str = "00000000002";
    const NOW: i64 = 1_800_000_000;

    fn video(id: &str) -> VideoInfo {
        VideoInfo {
            id: id.into(),
            title: id.into(),
            published_at: NOW,
            kind: None,
            views: None,
            duration: None,
        }
    }

    fn fixture() -> (Store, i64) {
        let store = Store::open_in_memory().unwrap();
        let category = store.create_category("Category").unwrap();
        let list = store.create_list(category, "List").unwrap();
        store
            .add_channel(
                list,
                &ChannelInfo {
                    id: CHANNEL.into(),
                    title: "Channel".into(),
                    handle: None,
                    avatar_url: None,
                },
            )
            .unwrap();
        store
            .upsert_videos(CHANNEL, &[video(FIRST), video(SECOND)], Origin::Rss, NOW)
            .unwrap();
        (store, list)
    }

    fn channel_target() -> TagTarget {
        TagTarget::Channel(CHANNEL.into())
    }

    fn first_video_target() -> TagTarget {
        TagTarget::Video(FIRST.into())
    }

    fn set(store: &Store, target: &TagTarget, names: &[&str]) {
        let names: Vec<_> = names.iter().map(|name| (*name).to_owned()).collect();
        store.set_tags(target, &names).unwrap();
    }

    fn channel_feed(store: &Store) -> Vec<Video> {
        store
            .feed(&FeedQuery::new(Scope::Channel(CHANNEL.into())), NOW)
            .unwrap()
    }

    #[test]
    fn normalises_caps_and_reuses_tag_names() {
        let (store, _) = fixture();
        let long = format!("{} tail", "é".repeat(49));
        set(
            &store,
            &channel_target(),
            &["\t##   Café  \n No\u{7}tes ", "cafe notes", "# # ", &long],
        );
        let tags = store.tags().unwrap();
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].name, "Café Notes");
        assert_eq!(tags[1].name, "é".repeat(49));

        set(&store, &first_video_target(), &["#CAFE notes"]);
        set(&store, &channel_target(), &["#cafe nôtes"]);
        assert_eq!(
            store.tags().unwrap(),
            [Tag {
                id: tags[0].id,
                name: "Café Notes".into(),
                channels: 1,
                videos: 1,
            }]
        );

        set(&store, &channel_target(), &[]);
        let remaining = store.tags().unwrap();
        assert_eq!((remaining[0].channels, remaining[0].videos), (0, 1));
        set(&store, &first_video_target(), &[" # "]);
        assert!(store.tags().unwrap().is_empty());
        assert_eq!(channel_feed(&store).len(), 2);
    }

    #[test]
    fn add_tag_is_idempotent_and_rename_checks_for_conflicts() {
        let (store, _) = fixture();
        store
            .write(|connection| {
                assert!(add_tag(connection, &channel_target(), "#Árbol")?);
                assert!(!add_tag(connection, &channel_target(), "arbol")?);
                assert!(add_tag(connection, &first_video_target(), "#Árbol")?);
                assert!(add_tag(connection, &first_video_target(), "Zorro")?);
                Ok(())
            })
            .unwrap();
        let tags = store.tags().unwrap();
        assert_eq!(tags[0].name, "Árbol");
        assert!(matches!(
            store.rename_tag(tags[0].id, "#ZÓRRO"),
            Err(Error::Duplicate)
        ));
        assert_eq!(store.tags().unwrap(), tags);
        assert!(matches!(
            store.rename_tag(tags[0].id, " ## "),
            Err(Error::EmptyName)
        ));
        store.rename_tag(tags[0].id, " # ARBOL ").unwrap();
        let renamed = &store.tags().unwrap()[0];
        assert_eq!(renamed.id, tags[0].id);
        assert_eq!(renamed.name, "ARBOL");
        assert_eq!((renamed.channels, renamed.videos), (1, 1));
    }

    #[test]
    fn unknown_targets_and_tags_are_rejected() {
        let (store, _) = fixture();
        for target in [
            TagTarget::Channel("missing".into()),
            TagTarget::Video("missing".into()),
        ] {
            assert!(matches!(store.set_tags(&target, &[]), Err(Error::NotFound)));
            assert!(matches!(
                store.write(|connection| add_tag(connection, &target, "Rust")),
                Err(Error::NotFound)
            ));
        }
        assert!(matches!(
            store.write(|connection| add_tag(connection, &channel_target(), " # ")),
            Err(Error::EmptyName)
        ));
        assert!(matches!(store.rename_tag(1, "Rust"), Err(Error::NotFound)));
        assert!(matches!(store.delete_tag(1), Err(Error::NotFound)));
        assert!(store.tags().unwrap().is_empty());
    }

    #[test]
    fn set_tags_and_delete_tag_prune_a_video_after_its_last_mark_is_removed() {
        for delete in [false, true] {
            let (store, list) = fixture();
            set(&store, &channel_target(), &["Channel tag"]);
            set(&store, &first_video_target(), &["Keep"]);
            store.remove_channel(list, CHANNEL).unwrap();
            let videos = channel_feed(&store);
            assert_eq!(videos.len(), 1);
            assert_eq!(videos[0].id, FIRST);
            assert_eq!(videos[0].channel_tags, ["Channel tag"]);

            set(&store, &first_video_target(), &["Still kept"]);
            assert_eq!(channel_feed(&store)[0].tags, ["Still kept"]);
            if delete {
                let tag = store
                    .tags()
                    .unwrap()
                    .into_iter()
                    .find(|tag| tag.videos == 1)
                    .unwrap();
                store.delete_tag(tag.id).unwrap();
            } else {
                set(&store, &first_video_target(), &[]);
            }
            assert!(channel_feed(&store).is_empty());
            assert!(matches!(store.channel_sync(CHANNEL), Err(Error::NotFound)));
            assert!(store.tags().unwrap().is_empty());
        }
    }

    #[test]
    fn feed_attaches_and_searches_video_and_channel_tags() {
        let (store, _) = fixture();
        set(&store, &channel_target(), &["Zulu", "Álpha"]);
        set(&store, &first_video_target(), &["zinc", "Écho"]);
        let channels = store.channels_in(&Scope::All).unwrap();
        assert_eq!(channels[0].tags, ["Álpha", "Zulu"]);

        let mut query = FeedQuery::new(Scope::All);
        query.search = "#alph".into();
        let videos = store.feed(&query, NOW).unwrap();
        assert_eq!(videos.len(), 2);
        assert!(
            videos
                .iter()
                .all(|video| video.channel_tags == ["Álpha", "Zulu"])
        );
        assert!(
            videos
                .iter()
                .find(|video| video.id == SECOND)
                .unwrap()
                .tags
                .is_empty()
        );

        query.search = "#alph #ech".into();
        let videos = store.feed(&query, NOW).unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].id, FIRST);
        assert_eq!(videos[0].tags, ["Écho", "zinc"]);
    }
}
