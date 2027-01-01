//! Export, import, backup and Google Takeout.

use crate::{
    store::{ensure_category, ensure_channel, ensure_list, link_channel, restore_video},
    *,
};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::HashSet;

const FORMAT: &str = "channel-shelf";
const VERSION: u64 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExportScope {
    All,
    Category(i64),
    List(i64),
}

/// How many new items an import added.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportSummary {
    pub categories: usize,
    pub lists: usize,
    /// Channels created, added to a list, or given a missing favourite or tag, each counted once.
    pub channels: usize,
    /// Videos given any missing mark or tag, each counted once.
    pub videos: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ExportType {
    Lists,
    Backup,
}

#[derive(Serialize, Deserialize)]
struct Document {
    format: String,
    version: u64,
    #[serde(rename = "type")]
    kind: ExportType,
    categories: Vec<CategoryRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    videos: Option<Records<VideoRecord>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    channels: Option<Records<BackupChannelRecord>>,
}

#[derive(Serialize, Deserialize)]
struct CategoryRecord {
    name: String,
    lists: Vec<ListRecord>,
}

#[derive(Serialize, Deserialize)]
struct ListRecord {
    name: String,
    channels: Records<ChannelRecord>,
}

#[derive(Serialize, Deserialize)]
struct ChannelRecord {
    id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    handle: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct BackupChannelRecord {
    #[serde(flatten)]
    channel: ChannelRecord,
    #[serde(skip_serializing_if = "Option::is_none")]
    favorite_at: Option<i64>,
    #[serde(
        default,
        deserialize_with = "tag_names",
        skip_serializing_if = "Vec::is_empty"
    )]
    tags: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct VideoRecord {
    id: String,
    title: String,
    channel_id: String,
    channel_title: String,
    published_at: i64,
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    views: Option<u64>,
    /// When `views` was read. Missing in older backups.
    #[serde(skip_serializing_if = "Option::is_none")]
    views_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    watched_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hidden_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    later_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    favorite_at: Option<i64>,
    #[serde(
        default,
        deserialize_with = "tag_names",
        skip_serializing_if = "Vec::is_empty"
    )]
    tags: Vec<String>,
}

#[derive(Serialize)]
#[serde(transparent)]
struct Records<T>(Vec<T>);

impl<'de, T: DeserializeOwned> Deserialize<'de> for Records<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let records = Vec::<Value>::deserialize(deserializer)?;
        Ok(Self(
            records
                .into_iter()
                .filter_map(|row| serde_json::from_value(row).ok())
                .collect(),
        ))
    }
}

fn tag_names<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<String>, D::Error> {
    let Value::Array(tags) = Value::deserialize(deserializer)? else {
        return Ok(Vec::new());
    };
    Ok(tags
        .into_iter()
        .filter_map(|tag| match tag {
            Value::String(name) => Some(name),
            _ => None,
        })
        .collect())
}

impl From<Channel> for BackupChannelRecord {
    fn from(channel: Channel) -> Self {
        Self {
            channel: ChannelRecord {
                id: channel.id,
                title: channel.title,
                handle: channel.handle,
            },
            favorite_at: channel.favorite_at,
            tags: channel.tags,
        }
    }
}

impl BackupChannelRecord {
    fn into_marked_channel(self) -> Option<Channel> {
        if !is_channel_id(&self.channel.id)
            || self.favorite_at.is_some_and(|at| !valid_timestamp(at))
            || (self.favorite_at.is_none() && self.tags.is_empty())
        {
            return None;
        }
        Some(Channel {
            id: self.channel.id,
            title: self.channel.title,
            handle: self.channel.handle,
            avatar_url: None,
            favorite_at: self.favorite_at,
            tags: self.tags,
        })
    }
}

impl From<Category> for CategoryRecord {
    fn from(category: Category) -> Self {
        Self {
            name: category.name,
            lists: category
                .lists
                .into_iter()
                .map(|list| ListRecord {
                    name: list.name,
                    channels: Records(
                        list.channels
                            .into_iter()
                            .map(|channel| ChannelRecord {
                                id: channel.id,
                                title: channel.title,
                                handle: channel.handle,
                            })
                            .collect(),
                    ),
                })
                .collect(),
        }
    }
}

impl From<Video> for VideoRecord {
    fn from(video: Video) -> Self {
        Self {
            id: video.id,
            title: video.title,
            channel_id: video.channel_id,
            channel_title: video.channel_title,
            published_at: video.published_at,
            kind: video.kind.as_str().to_owned(),
            views: video.views,
            views_at: video.views.and(Some(video.views_at)),
            duration: video.duration,
            watched_at: video.watched_at,
            hidden_at: video.hidden_at,
            later_at: video.later_at,
            favorite_at: video.favorite_at,
            tags: video.tags,
        }
    }
}

impl VideoRecord {
    fn into_marked_video(self) -> Option<Video> {
        let kind = match self.kind.as_str() {
            "video" => VideoKind::Video,
            "short" => VideoKind::Short,
            "live" => VideoKind::Live,
            _ => return None,
        };
        let marks = [
            self.watched_at,
            self.hidden_at,
            self.later_at,
            self.favorite_at,
        ];
        if !is_video_id(&self.id)
            || !is_channel_id(&self.channel_id)
            || !valid_timestamp(self.published_at)
            || (marks.iter().all(Option::is_none) && self.tags.is_empty())
            || !marks.into_iter().flatten().all(valid_timestamp)
        {
            return None;
        }
        // A count without its date would look like one from 1970.
        let views_at = self.views_at.filter(|at| *at > 0 && valid_timestamp(*at));
        Some(Video {
            id: self.id,
            title: self.title,
            channel_id: self.channel_id,
            channel_title: self.channel_title,
            published_at: self.published_at,
            kind,
            views: views_at.and(self.views),
            views_at: views_at.unwrap_or(0),
            duration: self.duration,
            watched_at: self.watched_at,
            hidden_at: self.hidden_at,
            later_at: self.later_at,
            favorite_at: self.favorite_at,
            tags: self.tags,
            channel_tags: Vec::new(),
        })
    }
}

fn valid_timestamp(seconds: i64) -> bool {
    seconds >= 0 && jiff::Timestamp::from_second(seconds).is_ok()
}

fn encode(
    categories: Vec<Category>,
    videos: Option<Vec<Video>>,
    channels: Option<Vec<Channel>>,
) -> Result<String> {
    let document = Document {
        format: FORMAT.to_owned(),
        version: VERSION,
        kind: if videos.is_some() {
            ExportType::Backup
        } else {
            ExportType::Lists
        },
        categories: categories.into_iter().map(CategoryRecord::from).collect(),
        videos: videos.map(|videos| Records(videos.into_iter().map(VideoRecord::from).collect())),
        channels: channels.map(|channels| {
            Records(
                channels
                    .into_iter()
                    .map(BackupChannelRecord::from)
                    .collect(),
            )
        }),
    };
    serde_json::to_string_pretty(&document).map_err(|error| Error::Format(error.to_string()))
}

/// The category and list structure with its channel memberships.
pub fn export(store: &Store, scope: &ExportScope) -> Result<String> {
    let mut categories = store.library()?;
    match *scope {
        ExportScope::All => {}
        ExportScope::Category(id) => categories.retain(|category| category.id == id),
        ExportScope::List(id) => categories.retain_mut(|category| {
            category.lists.retain(|list| list.id == id);
            !category.lists.is_empty()
        }),
    }
    if categories.is_empty() && *scope != ExportScope::All {
        return Err(Error::NotFound);
    }
    encode(categories, None, None)
}

/// The library, marked videos, and channel favourites and tags.
pub fn backup(store: &Store) -> Result<String> {
    let (categories, videos, channels) = store.backup_data()?;
    let channels = (!channels.is_empty()).then_some(channels);
    encode(categories, Some(videos), channels)
}

/// Merges an export or a backup in one transaction, without duplicates.
pub fn import(store: &Store, json: &str) -> Result<ImportSummary> {
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let mut value: Value = serde_json::from_str(json).map_err(|_| Error::NotAnExport)?;
    if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(Error::NotAnExport);
    }
    match value.get("version").and_then(Value::as_u64) {
        Some(VERSION) => {}
        Some(version) if version > VERSION => return Err(Error::NewerExport),
        _ => return Err(Error::NotAnExport),
    }
    if value.get("type").and_then(Value::as_str) == Some("lists") {
        // A list import cannot change activity even if the file contains extra fields.
        if let Value::Object(fields) = &mut value {
            fields.remove("videos");
            fields.remove("channels");
        }
    }
    let document: Document = serde_json::from_value(value).map_err(|_| Error::NotAnExport)?;
    let videos = match document.kind {
        ExportType::Lists => Records(Vec::new()),
        ExportType::Backup => document.videos.ok_or(Error::NotAnExport)?,
    };
    let channels = document
        .channels
        .into_iter()
        .flat_map(|records| records.0)
        .filter_map(BackupChannelRecord::into_marked_channel)
        .collect::<Vec<_>>();

    store.write(|connection| {
        let mut summary = ImportSummary::default();
        let mut added = HashSet::new();
        for category in document.categories {
            let (category_id, created) = ensure_category(connection, &category.name)?;
            summary.categories += usize::from(created);
            for list in category.lists {
                let (list_id, created) = ensure_list(connection, category_id, &list.name)?;
                summary.lists += usize::from(created);
                for channel in list.channels.0 {
                    if is_channel_id(&channel.id) {
                        let created = ensure_channel(
                            connection,
                            &channel.id,
                            &channel.title,
                            channel.handle.as_deref(),
                        )?;
                        if link_channel(connection, list_id, &channel.id)? || created {
                            added.insert(channel.id);
                        }
                    }
                }
            }
        }
        let mut created_from_records = HashSet::new();
        for channel in &channels {
            let (created, favorite_restored) = Store::restore_channel(connection, channel)?;
            if created {
                created_from_records.insert(channel.id.as_str());
            }
            if favorite_restored {
                added.insert(channel.id.clone());
            }
        }
        let mut restored_ids = HashSet::new();
        for video in videos
            .0
            .into_iter()
            .filter_map(VideoRecord::into_marked_video)
        {
            let (channel_created, marks_restored) = restore_video(connection, &video)?;
            if channel_created {
                added.insert(video.channel_id);
            }
            if marks_restored {
                restored_ids.insert(video.id);
            }
        }
        // Give marked videos a chance to retain their channel before restoring its tags.
        let mut discarded = HashSet::new();
        for id in created_from_records {
            if Store::discard_orphan_channel(connection, id)? {
                discarded.insert(id);
            } else {
                added.insert(id.to_owned());
            }
        }
        for channel in &channels {
            if !discarded.contains(channel.id.as_str())
                && Store::restore_channel_tags(connection, channel)?
            {
                added.insert(channel.id.clone());
            }
        }
        summary.channels = added.len();
        summary.videos = restored_ids.len();
        Ok(summary)
    })
}

/// Channels in a Takeout `subscriptions.csv`. Headers are localised: use positions.
pub fn parse_takeout(csv: &str) -> Result<Vec<ChannelInfo>> {
    let text = csv.strip_prefix('\u{feff}').unwrap_or(csv);
    let mut csv = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut seen = HashSet::new();
    let mut channels = Vec::new();
    for row in csv.records().filter_map(std::result::Result::ok) {
        let Some(id) = row.get(0).map(str::trim) else {
            continue;
        };
        if is_channel_id(id) && seen.insert(id.to_owned()) {
            channels.push(ChannelInfo {
                id: id.to_owned(),
                title: row.get(2).unwrap_or_default().to_owned(),
                handle: None,
                avatar_url: None,
            });
        }
    }
    if channels.is_empty() {
        Err(Error::NotAnExport)
    } else {
        Ok(channels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const A: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "UCbbbbbbbbbbbbbbbbbbbbbb";
    const C: &str = "UCcccccccccccccccccccccc";
    const V: &str = "aaaaaaaaaaa";
    const W: &str = "bbbbbbbbbbb";
    const NOW: i64 = 1_800_000_000;

    fn add_channel(store: &Store, list: i64, id: &str) {
        store
            .add_channel(
                list,
                &ChannelInfo {
                    id: id.into(),
                    title: format!("Channel {id}"),
                    handle: Some("@example".into()),
                    avatar_url: Some("https://yt3.ggpht.com/private-avatar".into()),
                },
            )
            .unwrap();
    }

    fn add_video(store: &Store, channel: &str, id: &str) {
        store
            .upsert_videos(
                channel,
                &[VideoInfo {
                    id: id.into(),
                    title: "Stored title".into(),
                    published_at: NOW - 500,
                    kind: Some(VideoKind::Short),
                    views: Some(u64::MAX),
                    duration: Some(12),
                }],
                store::Origin::Api,
                NOW,
            )
            .unwrap();
    }

    fn list_file(categories: Value) -> String {
        json!({ "format": FORMAT, "version": VERSION, "type": "lists", "categories": categories })
            .to_string()
    }

    fn backup_file(videos: Value) -> Value {
        json!({ "format": FORMAT, "version": VERSION, "type": "backup", "categories": [], "videos": videos })
    }

    fn marked_video(id: &str, channel: &str) -> Value {
        json!({
            "id": id, "title": "Backup title", "channel_id": channel,
            "channel_title": "Backup channel", "published_at": NOW - 400, "kind": "live",
            "views": 30, "duration": 3, "watched_at": NOW - 50, "hidden_at": NOW - 40, "later_at": NOW - 30
        })
    }

    #[test]
    fn list_and_category_export_keep_the_branch_with_no_activity_or_settings() {
        let store = Store::open_in_memory().unwrap();
        let first = store.create_category("First").unwrap();
        let second = store.create_category("Second").unwrap();
        let list = store.create_list(first, "List").unwrap();
        store.create_list(first, "Other").unwrap();
        store.create_list(second, "Elsewhere").unwrap();
        add_channel(&store, list, A);
        add_channel(&store, list, B);
        add_video(&store, A, V);
        store.set_watched(V, true, NOW).unwrap();
        store.set_favorite_channel(A, true, NOW).unwrap();
        store.set_favorite_channel(B, true, NOW).unwrap();
        store.set_favorite_video(V, true, NOW).unwrap();
        store
            .set_tags(&TagTarget::Channel(A.into()), &["Channel tag".into()])
            .unwrap();
        store
            .set_tags(&TagTarget::Video(V.into()), &["Video tag".into()])
            .unwrap();
        store.remove_channel(list, B).unwrap();
        store
            .set_setting("api_key", Some("test-key-should-not-be-exported"))
            .unwrap();

        let list_json = export(&store, &ExportScope::List(list)).unwrap();
        let value: Value = serde_json::from_str(&list_json).unwrap();
        assert_eq!(
            value,
            json!({
                "format": FORMAT, "version": VERSION, "type": "lists", "categories": [
                    { "name": "First", "lists": [{ "name": "List", "channels": [
                        { "id": A, "title": format!("Channel {A}"), "handle": "@example" }
                    ] }] }
                ]
            })
        );
        let category: Value =
            serde_json::from_str(&export(&store, &ExportScope::Category(first)).unwrap()).unwrap();
        assert_eq!(category["categories"].as_array().unwrap().len(), 1);
        assert_eq!(
            category["categories"][0]["lists"].as_array().unwrap().len(),
            2
        );
        let all: Value = serde_json::from_str(&export(&store, &ExportScope::All).unwrap()).unwrap();
        assert_eq!(all["categories"].as_array().unwrap().len(), 2);
        assert!(all.get("channels").is_none());
        assert!(all.get("videos").is_none());
        assert!(matches!(
            export(&store, &ExportScope::List(999)),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            export(&store, &ExportScope::Category(999)),
            Err(Error::NotFound)
        ));
    }

    #[test]
    fn list_imports_ignore_personal_fields_even_when_malformed() {
        let store = Store::open_in_memory().unwrap();
        let mut lists = json!({
            "format": FORMAT, "version": VERSION, "type": "lists", "categories": [
                { "name": "First", "lists": [{ "name": "List", "channels": [
                    { "id": A, "title": "Listed", "favorite_at": NOW, "tags": ["Nested"] }
                ] }] }
            ],
            "channels": [
                { "id": A, "title": "Listed", "favorite_at": NOW, "tags": ["Listed tag"] },
                { "id": B, "title": "Unlisted", "favorite_at": NOW, "tags": ["Unlisted tag"] }
            ],
            "videos": [marked_video(V, A)]
        });
        lists["videos"][0]["favorite_at"] = json!(NOW);
        lists["videos"][0]["tags"] = json!(["Video tag"]);
        assert_eq!(
            import(&store, &lists.to_string()).unwrap(),
            ImportSummary {
                categories: 1,
                lists: 1,
                channels: 1,
                videos: 0,
            }
        );
        add_video(&store, A, V);
        store.set_favorite_video(V, true, NOW - 5).unwrap();
        let before = backup(&store).unwrap();
        assert_eq!(
            import(&store, &lists.to_string()).unwrap(),
            ImportSummary::default()
        );
        lists["channels"] = json!("not an array");
        lists["videos"] = json!({ "not": "an array" });
        assert_eq!(
            import(&store, &lists.to_string()).unwrap(),
            ImportSummary::default()
        );
        assert_eq!(backup(&store).unwrap(), before);
        assert!(matches!(store.channel_sync(B), Err(Error::NotFound)));
        let library = store.library().unwrap();
        assert_eq!(library[0].lists[0].channels[0].favorite_at, None);
        assert!(store.tags().unwrap().is_empty());
    }

    #[test]
    fn backup_keeps_only_marked_videos_and_round_trips_orphans_without_secrets() {
        let source = Store::open_in_memory().unwrap();
        let category = source.create_category("First").unwrap();
        let list = source.create_list(category, "Library").unwrap();
        add_channel(&source, list, A);
        add_channel(&source, list, B);
        add_video(&source, A, V);
        add_video(&source, B, W);
        source.set_watched(V, true, NOW - 10).unwrap();
        source.set_hidden(V, true, NOW - 5).unwrap();
        source.set_later(V, true, NOW).unwrap();
        source.remove_channel(list, A).unwrap();
        source
            .set_setting("api_key", Some("test-key-should-not-be-exported"))
            .unwrap();
        source.set_setting("lang", Some("es")).unwrap();

        let file = backup(&source).unwrap();
        assert!(!file.contains("test-key-should-not-be-exported"));
        assert!(!file.contains("api_key"));
        assert!(!file.contains("private-avatar"));
        assert!(!file.contains("settings"));
        let value: Value = serde_json::from_str(&file).unwrap();
        assert_eq!(value["type"], "backup");
        assert!(value.get("channels").is_none());
        assert_eq!(
            value["videos"],
            json!([{
                "id": V, "title": "Stored title", "channel_id": A, "channel_title": format!("Channel {A}"),
                "published_at": NOW - 500, "kind": "short", "views": u64::MAX, "views_at": NOW, "duration": 12,
                "watched_at": NOW - 10, "hidden_at": NOW - 5, "later_at": NOW
            }])
        );
        assert_eq!(value["categories"][0]["lists"][0]["channels"][0]["id"], B);

        let dest = Store::open_in_memory().unwrap();
        let with_bom = format!("\u{feff}{file}");
        assert_eq!(
            import(&dest, &with_bom).unwrap(),
            ImportSummary {
                categories: 1,
                lists: 1,
                channels: 2,
                videos: 1
            }
        );
        assert_eq!(import(&dest, &file).unwrap(), ImportSummary::default());
        assert!(
            dest.channels_in(&Scope::Channel(A.into()))
                .unwrap()
                .is_empty()
        );
        assert!(dest.setting("api_key").unwrap().is_none());
        let videos = dest.feed(&FeedQuery::new(Scope::Watched), NOW).unwrap();
        let restored = &videos[0];
        assert_eq!(restored.id, V);
        assert_eq!(restored.channel_id, A);
        assert_eq!(restored.views, Some(u64::MAX));
        assert_eq!(restored.views_at, NOW);
        assert_eq!(restored.watched_at, Some(NOW - 10));
        assert_eq!(restored.hidden_at, Some(NOW - 5));
        assert_eq!(restored.later_at, Some(NOW));
        assert!(
            dest.feed(&FeedQuery::new(Scope::All), NOW)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn backup_round_trips_favourites_and_tags_outside_lists() {
        let source = Store::open_in_memory().unwrap();
        let category = source.create_category("First").unwrap();
        let list = source.create_list(category, "Library").unwrap();
        add_channel(&source, list, A);
        add_channel(&source, list, B);
        add_video(&source, B, V);
        add_video(&source, B, W);
        source.set_favorite_channel(A, true, NOW - 20).unwrap();
        source.set_favorite_video(V, true, NOW - 10).unwrap();
        source
            .set_tags(&TagTarget::Channel(B.into()), &["Channel tag".into()])
            .unwrap();
        source
            .set_tags(&TagTarget::Video(W.into()), &["Video tag".into()])
            .unwrap();
        source.remove_channel(list, A).unwrap();
        source.remove_channel(list, B).unwrap();

        let file = backup(&source).unwrap();
        let value: Value = serde_json::from_str(&file).unwrap();
        assert_eq!(value["version"], 1);
        assert_eq!(
            value["channels"],
            json!([
                { "id": A, "title": format!("Channel {A}"), "handle": "@example", "favorite_at": NOW - 20 },
                { "id": B, "title": format!("Channel {B}"), "handle": "@example", "tags": ["Channel tag"] }
            ])
        );
        assert_eq!(value["videos"][0]["favorite_at"], NOW - 10);
        assert!(value["videos"][0].get("tags").is_none());
        assert_eq!(value["videos"][1]["tags"], json!(["Video tag"]));
        assert!(value["videos"][1].get("favorite_at").is_none());
        assert!(value["videos"][1].get("channel_tags").is_none());

        let dest = Store::open_in_memory().unwrap();
        assert_eq!(
            import(&dest, &file).unwrap(),
            ImportSummary {
                categories: 1,
                lists: 1,
                channels: 2,
                videos: 2,
            }
        );
        assert_eq!(import(&dest, &file).unwrap(), ImportSummary::default());
        assert_eq!(backup(&dest).unwrap(), file);
        let library = dest.library().unwrap();
        assert!(library[0].lists[0].channels.is_empty());
        dest.delete_list(library[0].lists[0].id).unwrap();
        let favorites = dest.channels_in(&Scope::FavoriteChannels).unwrap();
        assert_eq!(favorites[0].id, A);
        assert_eq!(favorites[0].favorite_at, Some(NOW - 20));
        let favorites = dest
            .feed(&FeedQuery::new(Scope::FavoriteVideos), NOW)
            .unwrap();
        assert_eq!(favorites[0].id, V);
        assert_eq!(favorites[0].favorite_at, Some(NOW - 10));
        assert_eq!(favorites[0].channel_tags, ["Channel tag"]);
        let tags = dest.tags().unwrap();
        let tag = tags.iter().find(|tag| tag.name == "Video tag").unwrap();
        let videos = dest.feed(&FeedQuery::new(Scope::Tag(tag.id)), NOW).unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].id, W);
        assert_eq!(videos[0].tags, ["Video tag"]);
        assert_eq!(videos[0].channel_tags, ["Channel tag"]);
        assert_eq!(videos[0].favorite_at, None);
    }

    #[test]
    fn a_known_channel_joining_a_known_list_counts_as_new() {
        let store = Store::open_in_memory().unwrap();
        let category = store.create_category("C").unwrap();
        let first = store.create_list(category, "First").unwrap();
        store.create_list(category, "Second").unwrap();
        add_channel(&store, first, A);
        let file = list_file(json!([{ "name": "C", "lists": [
            { "name": "First", "channels": [{ "id": A, "title": "A" }] },
            { "name": "Second", "channels": [{ "id": A, "title": "A" }] }
        ] }]));
        assert_eq!(import(&store, &file).unwrap().channels, 1);
        assert_eq!(import(&store, &file).unwrap(), ImportSummary::default());
    }

    #[test]
    fn a_restored_view_count_needs_its_date() {
        for (views_at, expected) in [(None, None), (Some(-5), None), (Some(NOW), Some(30))] {
            let store = Store::open_in_memory().unwrap();
            let mut video = marked_video(V, A);
            video["views_at"] = json!(views_at);
            import(&store, &backup_file(json!([video])).to_string()).unwrap();
            let videos = store.feed(&FeedQuery::new(Scope::Watched), NOW).unwrap();
            assert_eq!(videos[0].views, expected);
        }
    }

    #[test]
    fn restored_api_details_expire_like_the_others() {
        const DAY: i64 = 86_400;
        let store = Store::open_in_memory().unwrap();
        let mut from_api = marked_video(V, A);
        from_api["views_at"] = json!(NOW);
        let mut from_rss = marked_video(W, A);
        from_rss["views_at"] = json!(NOW);
        from_rss["duration"] = json!(null);
        import(
            &store,
            &backup_file(json!([from_api, from_rss])).to_string(),
        )
        .unwrap();
        let details = || {
            let mut videos = store.feed(&FeedQuery::new(Scope::Watched), NOW).unwrap();
            videos.sort_by(|a, b| a.id.cmp(&b.id));
            let details = videos.iter().map(|video| (video.views, video.duration));
            details.collect::<Vec<_>>()
        };
        store.purge_stale_api_data(NOW + 29 * DAY).unwrap();
        assert_eq!(details(), [(Some(30), Some(3)), (Some(30), None)]);
        store.purge_stale_api_data(NOW + 31 * DAY).unwrap();
        assert_eq!(details(), [(None, None), (Some(30), None)]);
    }

    #[test]
    fn imports_merge_folded_names_and_skip_invalid_channels() {
        let store = Store::open_in_memory().unwrap();
        let category = store.create_category("Programación").unwrap();
        let list = store.create_list(category, "Árbol").unwrap();
        add_channel(&store, list, A);
        let file = list_file(json!([{
            "name": "  PROGRAMACION ",
            "lists": [
                { "name": "arbol", "channels": [
                    { "id": A, "title": "Outdated title" },
                    { "id": "bad", "title": "Invalid" },
                    { "id": 50, "title": "Invalid shape" },
                    { "id": B, "title": "New" }
                ] },
                { "name": "  Mi\tLista ", "channels": [
                    { "id": B, "title": "Duplicate membership in another list" },
                    { "id": B, "title": "Duplicate row" }
                ] }
            ]
        }]));
        assert_eq!(
            import(&store, &file).unwrap(),
            ImportSummary {
                categories: 0,
                lists: 1,
                channels: 1,
                videos: 0
            }
        );
        assert_eq!(import(&store, &file).unwrap(), ImportSummary::default());
        let library = store.library().unwrap();
        assert_eq!(library[0].name, "Programación");
        assert_eq!(library[0].lists[0].name, "Árbol");
        assert_eq!(library[0].lists[1].name, "Mi Lista");
        assert_eq!(
            library[0].lists[0].channels[0].title,
            format!("Channel {A}")
        );
        assert_eq!(library[0].lists[1].channels.len(), 1);
    }

    #[test]
    fn imports_merge_marks_and_tags_and_count_each_channel_and_video_once() {
        let store = Store::open_in_memory().unwrap();
        let category = store.create_category("First").unwrap();
        let list = store.create_list(category, "List").unwrap();
        add_channel(&store, list, A);
        add_video(&store, A, V);
        store.set_watched(V, true, NOW - 10).unwrap();
        store.set_hidden(V, true, NOW - 9).unwrap();
        store.set_favorite_channel(A, true, NOW - 8).unwrap();
        store.set_favorite_video(V, true, NOW - 7).unwrap();
        store
            .set_tags(
                &TagTarget::Channel(A.into()),
                &["Café".into(), "Keep channel".into()],
            )
            .unwrap();
        store
            .set_tags(
                &TagTarget::Video(V.into()),
                &["Café".into(), "Keep video".into()],
            )
            .unwrap();

        let mut first = marked_video(V, A);
        first["hidden_at"] = Value::Null;
        first["later_at"] = Value::Null;
        first["tags"] = json!(["#CAFE", "Add video"]);
        let mut second = marked_video(V, A);
        second["favorite_at"] = json!(NOW - 60);
        let mut file = backup_file(json!([first, second]));
        file["channels"] = json!([
            { "id": A, "title": "Backup channel", "favorite_at": NOW - 90, "tags": ["#CAFE", "Add channel"] },
            { "id": A, "title": "Backup channel", "tags": ["Another channel tag"] }
        ]);
        let file = file.to_string();
        assert_eq!(
            import(&store, &file).unwrap(),
            ImportSummary {
                channels: 1,
                videos: 1,
                ..ImportSummary::default()
            }
        );
        assert_eq!(import(&store, &file).unwrap(), ImportSummary::default());
        let videos = store.feed(&FeedQuery::new(Scope::Hidden), NOW).unwrap();
        assert_eq!(videos[0].watched_at, Some(NOW - 10));
        assert_eq!(videos[0].hidden_at, Some(NOW - 9));
        assert_eq!(videos[0].later_at, Some(NOW - 30));
        assert_eq!(videos[0].favorite_at, Some(NOW - 7));
        assert_eq!(videos[0].tags, ["Add video", "Café", "Keep video"]);
        assert_eq!(videos[0].title, "Stored title");
        let library = store.library().unwrap();
        let channel = &library[0].lists[0].channels[0];
        assert_eq!(channel.favorite_at, Some(NOW - 8));
        assert_eq!(
            channel.tags,
            ["Add channel", "Another channel tag", "Café", "Keep channel"]
        );
    }

    #[test]
    fn invalid_video_rows_and_wrong_owners_do_not_block_backup_import() {
        let store = Store::open_in_memory().unwrap();
        let mut bad_date = marked_video("ddddddddddd", C);
        bad_date["published_at"] = json!(i64::MAX);
        let mut negative_mark = marked_video("eeeeeeeeeee", C);
        negative_mark["watched_at"] = json!(-1);
        let mut malformed_mark = marked_video("fffffffffff", C);
        malformed_mark["watched_at"] = json!("not a date");
        let mut bad_kind = marked_video("ggggggggggg", C);
        bad_kind["kind"] = json!("unknown");
        let mut unmarked = marked_video("hhhhhhhhhhh", C);
        unmarked["watched_at"] = Value::Null;
        unmarked["hidden_at"] = Value::Null;
        unmarked["later_at"] = Value::Null;
        let mut wrong_owner = marked_video(V, C);
        wrong_owner["tags"] = json!(["Wrong owner"]);
        let file = backup_file(json!([
            marked_video(V, "invalid"),
            marked_video("invalid", C),
            bad_date,
            negative_mark,
            malformed_mark,
            bad_kind,
            unmarked,
            marked_video(V, A),
            wrong_owner,
            marked_video(W, B)
        ]))
        .to_string();
        assert_eq!(
            import(&store, &file).unwrap(),
            ImportSummary {
                channels: 2,
                videos: 2,
                ..ImportSummary::default()
            }
        );
        assert!(matches!(store.channel_sync(C), Err(Error::NotFound)));
        assert!(store.tags().unwrap().is_empty());
        let videos = store.feed(&FeedQuery::new(Scope::Watched), NOW).unwrap();
        assert_eq!(
            videos
                .iter()
                .map(|video| video.channel_id.as_str())
                .collect::<Vec<_>>(),
            [A, B]
        );
    }

    #[test]
    fn backup_skips_bad_channel_rows_bad_tags_and_orphans() {
        const D: &str = "UCdddddddddddddddddddddd";
        const E: &str = "UCeeeeeeeeeeeeeeeeeeeeee";
        let store = Store::open_in_memory().unwrap();
        let mut video = marked_video(V, A);
        video["tags"] = json!([null, 3, [], { "name": "Malformed" }, " # ", "Working video tag"]);
        let mut malformed_tags = marked_video(W, A);
        malformed_tags["tags"] = json!({ "name": "Not an array" });
        let invalid_tag_only_video = json!({
            "id": "ddddddddddd", "title": "No valid tags", "channel_id": D,
            "channel_title": "Invalid tag only", "published_at": NOW, "kind": "video",
            "tags": ["   ", " # ", null]
        });
        let mut negative_favorite = marked_video("eeeeeeeeeee", E);
        negative_favorite["favorite_at"] = json!(-1);
        let mut file = backup_file(json!([
            video,
            malformed_tags,
            invalid_tag_only_video,
            negative_favorite
        ]));
        file["channels"] = json!([
            null,
            { "id": "invalid", "title": "Bad ID", "favorite_at": NOW },
            { "id": B, "title": [], "favorite_at": NOW },
            { "id": B, "title": "Wrong timestamp type", "favorite_at": "bad" },
            { "id": B, "title": "Negative timestamp", "favorite_at": -1 },
            { "id": B, "title": "Out of range", "favorite_at": i64::MAX },
            { "id": C, "title": "Orphan", "tags": ["Nobody uses this"] },
            { "id": A, "title": "Tagged channel", "tags": ["Working channel tag", {}, " "] }
        ]);
        let file = file.to_string();
        assert_eq!(
            import(&store, &file).unwrap(),
            ImportSummary {
                channels: 1,
                videos: 2,
                ..ImportSummary::default()
            }
        );
        assert_eq!(import(&store, &file).unwrap(), ImportSummary::default());
        for id in [B, C, D, E] {
            assert!(matches!(store.channel_sync(id), Err(Error::NotFound)));
        }
        let tags = store.tags().unwrap();
        assert_eq!(tags.len(), 2);
        assert_eq!(
            (&*tags[0].name, tags[0].channels, tags[0].videos),
            ("Working channel tag", 1, 0)
        );
        assert_eq!(
            (&*tags[1].name, tags[1].channels, tags[1].videos),
            ("Working video tag", 0, 1)
        );
    }

    #[test]
    fn imports_classify_invalid_and_future_documents_and_roll_back_a_bad_name() {
        let store = Store::open_in_memory().unwrap();
        let initial = list_file(json!([{ "name": "Keep", "lists": [] }]));
        import(&store, &initial).unwrap();
        for invalid in [
            "ไม่ใช่ JSON",
            r#"{"format":"other","version":2}"#,
            r#"{"format":"channel-shelf","version":0}"#,
            r#"{"format":"channel-shelf","version":1,"type":"unknown","categories":[]}"#,
        ] {
            assert!(matches!(import(&store, invalid), Err(Error::NotAnExport)));
        }
        let newer = r#"{"format":"channel-shelf","version":2,"type":"future-format"}"#;
        assert!(matches!(import(&store, newer), Err(Error::NewerExport)));

        let bad = list_file(json!([
            { "name": "Rollback", "lists": [{ "name": "List", "channels": [{ "id": A, "title": "Channel" }] }] },
            { "name": "Another rollback", "lists": [{ "name": " \u{0001} ", "channels": [] }] }
        ]));
        assert!(matches!(import(&store, &bad), Err(Error::EmptyName)));
        assert_eq!(store.library().unwrap()[0].name, "Keep");
        assert_eq!(store.library().unwrap().len(), 1);
        assert!(matches!(store.channel_sync(A), Err(Error::NotFound)));
    }

    #[test]
    fn takeout_uses_positions_after_bom_and_localized_headers() {
        let csv = format!(
            "\u{feff}ID del canal,URL del canal,Título del canal\r\n\
             {A},https://www.youtube.com/channel/{A},\"Hola, \"\"mundo\"\"\"\r\n\
             bad,ignored,Invalid\r\n\
             {A},ignored,Duplicate\r\n\
             {B},ignored,\"Otro\ncanal\"\r\n"
        );
        let channels = parse_takeout(&csv).unwrap();
        assert_eq!(channels.len(), 2);
        assert_eq!(
            channels[0],
            ChannelInfo {
                id: A.into(),
                title: "Hola, \"mundo\"".into(),
                handle: None,
                avatar_url: None,
            }
        );
        assert_eq!(channels[1].title, "Otro\ncanal");
        assert!(matches!(
            parse_takeout("id,url,title\ninvalid,irrelevant,Title"),
            Err(Error::NotAnExport)
        ));
    }
}
