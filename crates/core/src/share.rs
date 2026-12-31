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
    /// Channels that are new or were added to another list.
    pub channels: usize,
    /// Videos whose watched, hidden or watch-later marks were restored.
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
        let marks = [self.watched_at, self.hidden_at, self.later_at];
        if !is_video_id(&self.id)
            || !is_channel_id(&self.channel_id)
            || !valid_timestamp(self.published_at)
            || marks.iter().all(Option::is_none)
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
        })
    }
}

fn valid_timestamp(seconds: i64) -> bool {
    seconds >= 0 && jiff::Timestamp::from_second(seconds).is_ok()
}

fn encode(categories: Vec<Category>, videos: Option<Vec<Video>>) -> Result<String> {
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
    };
    serde_json::to_string_pretty(&document).map_err(|error| Error::Format(error.to_string()))
}

/// Categories, lists and channels only: no activity, no settings.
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
    encode(categories, None)
}

/// Everything `export` writes plus marked videos. Never the API key.
pub fn backup(store: &Store) -> Result<String> {
    let (categories, videos) = store.backup_data()?;
    encode(categories, Some(videos))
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
        }
    }
    let document: Document = serde_json::from_value(value).map_err(|_| Error::NotAnExport)?;
    let videos = match document.kind {
        ExportType::Lists => Records(Vec::new()),
        ExportType::Backup => document.videos.ok_or(Error::NotAnExport)?,
    };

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

    fn backup_file(videos: Value) -> String {
        json!({ "format": FORMAT, "version": VERSION, "type": "backup", "categories": [], "videos": videos }).to_string()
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
        add_video(&store, A, V);
        store.set_watched(V, true, NOW).unwrap();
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
            import(&store, &backup_file(json!([video]))).unwrap();
            let videos = store.feed(&FeedQuery::new(Scope::Watched), NOW).unwrap();
            assert_eq!(videos[0].views, expected);
        }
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
    fn imports_keep_existing_marks_and_count_only_newly_restored_marks_once_per_video() {
        let store = Store::open_in_memory().unwrap();
        let category = store.create_category("First").unwrap();
        let list = store.create_list(category, "List").unwrap();
        add_channel(&store, list, A);
        add_video(&store, A, V);
        store.set_watched(V, true, NOW - 10).unwrap();
        store.set_hidden(V, true, NOW - 9).unwrap();

        let mut first = marked_video(V, A);
        first["hidden_at"] = Value::Null;
        first["later_at"] = Value::Null;
        let second = marked_video(V, A);
        let file = backup_file(json!([first, second]));
        assert_eq!(
            import(&store, &file).unwrap(),
            ImportSummary {
                videos: 1,
                ..ImportSummary::default()
            }
        );
        assert_eq!(import(&store, &file).unwrap(), ImportSummary::default());
        let videos = store.feed(&FeedQuery::new(Scope::Hidden), NOW).unwrap();
        assert_eq!(videos[0].watched_at, Some(NOW - 10));
        assert_eq!(videos[0].hidden_at, Some(NOW - 9));
        assert_eq!(videos[0].later_at, Some(NOW - 30));
        assert_eq!(videos[0].title, "Stored title");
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
        let file = backup_file(json!([
            marked_video(V, "invalid"),
            marked_video("invalid", C),
            bad_date,
            negative_mark,
            malformed_mark,
            bad_kind,
            unmarked,
            marked_video(V, A),
            marked_video(V, C),
            marked_video(W, B)
        ]));
        assert_eq!(
            import(&store, &file).unwrap(),
            ImportSummary {
                channels: 2,
                videos: 2,
                ..ImportSummary::default()
            }
        );
        assert!(matches!(store.channel_sync(C), Err(Error::NotFound)));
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
