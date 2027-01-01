use super::*;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const A: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "UCbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "UCcccccccccccccccccccccc";
const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let clock = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let path = std::env::temp_dir().join(format!(
            "channel-shelf-{}-{}-{}",
            std::process::id(),
            clock.as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn channel(id: &str, title: &str) -> ChannelInfo {
    ChannelInfo {
        id: id.into(),
        title: title.into(),
        handle: None,
        avatar_url: None,
    }
}

fn video(number: u32, kind: Option<VideoKind>) -> VideoInfo {
    VideoInfo {
        id: format!("{number:011}"),
        title: format!("Vídeo {number}"),
        published_at: NOW - i64::from(number) * DAY,
        kind,
        views: None,
        duration: None,
    }
}

fn store_with_list() -> (Store, i64, i64) {
    let store = Store::open_in_memory().unwrap();
    let category = store.create_category("Category").unwrap();
    let list = store.create_list(category, "List").unwrap();
    store.add_channel(list, &channel(A, "Álpha")).unwrap();
    (store, category, list)
}

fn videos(store: &Store, scope: Scope) -> Vec<Video> {
    store.feed(&FeedQuery::new(scope), NOW).unwrap()
}

#[test]
fn migrates_new_file_and_reopens_with_wal_and_foreign_keys() {
    let temp = TempDir::new();
    let path = temp.0.join("nested").join("data.sqlite");
    {
        let store = Store::open(&path).unwrap();
        let connection = store.lock();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let journal: String = connection
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        let foreign_keys: bool = connection
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();
        let busy: i64 = connection
            .pragma_query_value(None, "busy_timeout", |row| row.get(0))
            .unwrap();
        assert_eq!(
            (version, journal.as_str(), foreign_keys, busy),
            (2, "wal", true, 5000)
        );
        drop(connection);
        let category = store.create_category("Coding").unwrap();
        let list = store.create_list(category, "Rust").unwrap();
        store.add_channel(list, &channel(A, "Álpha")).unwrap();
        let video = video(1, Some(VideoKind::Live));
        store.upsert_videos(A, &[video], Origin::Rss, NOW).unwrap();
        store.set_watched("00000000001", true, NOW).unwrap();
        store.set_setting("sort", Some("oldest")).unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(store.library().unwrap()[0].lists[0].channels[0].id, A);
    assert_eq!(store.setting("sort").unwrap().as_deref(), Some("oldest"));
    assert_eq!(videos(&store, Scope::Watched)[0].kind, VideoKind::Live);
}

#[test]
fn newer_schema_is_rejected_before_wal_and_failed_migration_rolls_back() {
    let temp = TempDir::new();
    let newer = temp.0.join("newer.sqlite");
    {
        let connection = Connection::open(&newer).unwrap();
        connection.pragma_update(None, "user_version", 9).unwrap();
    }
    let Err(error) = Store::open(&newer) else {
        panic!("newer schema was accepted")
    };
    assert!(error.to_string().contains("version 9"));
    let connection = Connection::open(&newer).unwrap();
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let journal: String = connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    assert_eq!((version, journal.as_str()), (9, "delete"));

    let broken = temp.0.join("broken.sqlite");
    let connection = Connection::open(&broken).unwrap();
    connection
        .execute("CREATE TABLE lists (id INTEGER)", [])
        .unwrap();
    assert!(Store::open(&broken).is_err());
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let categories: bool = connection
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name='categories')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!((version, categories), (0, false));
}

fn create_v1_database(path: &Path) -> Connection {
    let connection = Connection::open(path).unwrap();
    connection.execute_batch(schema::V1_SQL).unwrap();
    connection
        .execute_batch(
            "INSERT INTO categories VALUES (1, 'Coding', 'coding');
             INSERT INTO lists VALUES (2, 1, 'Rust', 'rust');
             INSERT INTO settings VALUES ('sort', 'oldest');
             PRAGMA user_version=1;",
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO channels (id, title, handle, popular_at, history_at)
             VALUES (?1, 'Alpha', '@alpha', 10, 20)",
            [A],
        )
        .unwrap();
    connection
        .execute("INSERT INTO list_channels VALUES (2, ?1)", [A])
        .unwrap();
    connection
        .execute(
            "INSERT INTO videos (id, channel_id, title, published_at, kind, watched_at, later_at)
             VALUES ('00000000001', ?1, 'First video', 30, 'short', 40, 50)",
            [A],
        )
        .unwrap();
    connection
}

#[test]
fn migrates_v1_file_and_preserves_its_data() {
    let temp = TempDir::new();
    let path = temp.0.join("v1.sqlite");
    drop(create_v1_database(&path));

    let store = Store::open(&path).unwrap();
    let version: i64 = store
        .lock()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 2);
    let library = store.library().unwrap();
    assert_eq!(library[0].name, "Coding");
    assert_eq!(library[0].lists[0].name, "Rust");
    let channel = &library[0].lists[0].channels[0];
    assert_eq!(channel.id, A);
    assert_eq!(channel.handle.as_deref(), Some("@alpha"));
    assert_eq!(channel.favorite_at, None);
    assert!(channel.tags.is_empty());
    assert_eq!(
        store.channel_sync(A).unwrap(),
        ChannelSync {
            popular_at: Some(10),
            history_at: Some(20),
        }
    );
    assert_eq!(store.setting("sort").unwrap().as_deref(), Some("oldest"));
    let marked = videos(&store, Scope::Watched);
    assert_eq!(marked.len(), 1);
    let video = &marked[0];
    assert_eq!(video.title, "First video");
    assert_eq!(video.kind, VideoKind::Short);
    assert_eq!(video.watched_at, Some(40));
    assert_eq!(video.later_at, Some(50));
    assert_eq!(video.favorite_at, None);
    assert!(video.tags.is_empty());
}

#[test]
fn a_failure_at_the_end_of_the_v2_migration_rolls_back() {
    let temp = TempDir::new();
    let path = temp.0.join("broken-v1.sqlite");
    create_v1_database(&path)
        .execute("CREATE INDEX tag_videos ON videos(title)", [])
        .unwrap();

    let Err(error) = Store::open(&path) else {
        panic!("migration with a conflicting index succeeded");
    };
    assert!(error.to_string().contains("tag_videos"));
    let connection = Connection::open(&path).unwrap();
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 1);
    let changed: bool = connection
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name IN
                 ('tags', 'channel_tags', 'video_tags', 'favorite_channels', 'favorite_videos'))
             OR EXISTS (SELECT 1 FROM pragma_table_info('channels') WHERE name='favorite_at')
             OR EXISTS (SELECT 1 FROM pragma_table_info('videos') WHERE name='favorite_at')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!changed);
    connection.execute("DROP INDEX tag_videos", []).unwrap();
    drop(connection);

    let store = Store::open(&path).unwrap();
    assert_eq!(videos(&store, Scope::Watched)[0].title, "First video");
}

#[test]
fn names_are_normalized_and_folded_for_identity_and_ordering() {
    let store = Store::open_in_memory().unwrap();
    let zoo = store.create_category("Zoo").unwrap();
    let alpha = store.create_category("  Álpha\t  café\u{0000} ").unwrap();
    assert_eq!(store.create_category("ALPHA CAFE").unwrap(), alpha);
    assert!(matches!(
        store.create_category(" \u{0001}\n "),
        Err(Error::EmptyName)
    ));
    assert!(matches!(
        store.rename_category(zoo, "alpha cafe"),
        Err(Error::Duplicate)
    ));
    store.rename_category(alpha, "ALPHA CAFÉ").unwrap();

    let zlist = store.create_list(alpha, "Zorro").unwrap();
    let alist = store.create_list(alpha, "Árbol").unwrap();
    assert!(matches!(
        store.create_list(alpha, "arbol"),
        Err(Error::Duplicate)
    ));
    assert!(matches!(
        store.rename_list(zlist, "ARBOL"),
        Err(Error::Duplicate)
    ));
    assert!(matches!(
        store.rename_list(zlist, " \u{0002} "),
        Err(Error::EmptyName)
    ));
    let another = store.create_list(zoo, "arbol").unwrap();
    assert_ne!(alist, another);
    store.rename_list(alist, "árBOL").unwrap();

    let long_name = "é".repeat(201);
    store.create_list(zoo, &long_name).unwrap();
    let library = store.library().unwrap();
    assert_eq!(
        library
            .iter()
            .map(|category| category.name.as_str())
            .collect::<Vec<_>>(),
        ["ALPHA CAFÉ", "Zoo"]
    );
    assert_eq!(
        library[0]
            .lists
            .iter()
            .map(|list| list.name.as_str())
            .collect::<Vec<_>>(),
        ["árBOL", "Zorro"]
    );
    assert_eq!(library[1].lists[1].name.chars().count(), 200);
}

#[test]
fn membership_is_idempotent_and_channel_metadata_is_preserved() {
    let (store, category, list) = store_with_list();
    let second_list = store.create_list(category, "Second").unwrap();
    let mut updated = channel(B, "Zebra");
    updated.handle = Some("@zebra".into());
    updated.avatar_url = Some("https://yt3.ggpht.com/avatar".into());
    store.add_channel(list, &updated).unwrap();
    store.add_channel(list, &updated).unwrap();
    store
        .add_channel(second_list, &channel(B, "Zebra"))
        .unwrap();
    updated.avatar_url = Some("https://example.com/bad".into());
    store.add_channel(second_list, &updated).unwrap();

    let channels = store.channels_in(&Scope::Category(category)).unwrap();
    assert_eq!(
        channels
            .iter()
            .map(|channel| channel.id.as_str())
            .collect::<Vec<_>>(),
        [A, B]
    );
    assert_eq!(channels[1].handle.as_deref(), Some("@zebra"));
    assert_eq!(
        channels[1].avatar_url.as_deref(),
        Some("https://yt3.ggpht.com/avatar")
    );
    store
        .set_channel_lists(B, &[second_list, second_list])
        .unwrap();
    assert_eq!(store.channels_in(&Scope::List(list)).unwrap()[0].id, A);
    assert_eq!(
        store.channels_in(&Scope::List(second_list)).unwrap()[0].id,
        B
    );
    assert_eq!(store.channels_in(&Scope::Watched).unwrap(), channels);
    assert_eq!(store.channels_in(&Scope::Hidden).unwrap(), channels);
    assert_eq!(store.channels_in(&Scope::WatchLater).unwrap(), channels);
    assert_eq!(
        store.channels_in(&Scope::Channel(B.into())).unwrap(),
        [channels[1].clone()]
    );
}

#[test]
fn unknown_mutation_ids_report_not_found_and_leave_existing_data_alone() {
    let (store, category, list) = store_with_list();
    let missing = 999;
    let active = video(1, None);
    store
        .upsert_videos(A, std::slice::from_ref(&active), Origin::Rss, NOW)
        .unwrap();
    assert!(matches!(
        store.create_list(missing, "Missing"),
        Err(Error::NotFound)
    ));
    for result in [
        store.rename_category(missing, "Changed"),
        store.rename_category(missing, ""),
        store.rename_list(missing, "Changed"),
        store.rename_list(missing, ""),
        store.delete_category(missing),
        store.delete_list(missing),
        store.add_channel(missing, &channel(B, "Unknown")),
        store.set_channel_lists(A, &[list, missing]),
        store.set_channel_lists(B, &[]),
        store.remove_channel(missing, A),
        store.remove_channel(list, B),
        store.set_watched("x", true, NOW),
        store.set_hidden("x", false, NOW),
        store.set_later("x", false, NOW),
        store.set_favorite_channel(B, true, NOW),
        store.set_favorite_channel(B, false, NOW),
        store.set_favorite_video("x", true, NOW),
        store.set_favorite_video("x", false, NOW),
        store.set_channel_sync(B, ChannelSync::default()),
        store.remove_missing(&[active.id.clone(), "missing".into()]),
    ] {
        assert!(matches!(result, Err(Error::NotFound)), "{result:?}");
    }
    assert!(matches!(
        store.upsert_videos(B, &[], Origin::Rss, NOW),
        Err(Error::NotFound)
    ));
    assert!(matches!(store.channel_sync(B), Err(Error::NotFound)));
    assert_eq!(
        store.channels_in(&Scope::Category(category)).unwrap()[0].id,
        A
    );
    assert_eq!(videos(&store, Scope::All)[0].id, active.id);
}

#[test]
fn feed_scopes_deduplicate_and_marks_are_independent() {
    let (store, category, list) = store_with_list();
    let another = store.create_list(category, "Another").unwrap();
    store.add_channel(another, &channel(A, "Álpha")).unwrap();
    store.add_channel(list, &channel(B, "Beta")).unwrap();
    let short = video(1, Some(VideoKind::Short));
    let live = video(2, Some(VideoKind::Live));
    let plain = video(3, None);
    store
        .upsert_videos(A, &[short.clone(), live.clone()], Origin::Rss, NOW)
        .unwrap();
    store
        .upsert_videos(B, std::slice::from_ref(&plain), Origin::Rss, NOW)
        .unwrap();
    assert_eq!(videos(&store, Scope::Category(category)).len(), 3);
    assert_eq!(videos(&store, Scope::List(another)).len(), 2);

    store.set_watched(&short.id, true, NOW - 2).unwrap();
    store.set_hidden(&short.id, true, NOW - 1).unwrap();
    store.set_later(&short.id, true, NOW).unwrap();
    store.set_watched(&live.id, true, NOW).unwrap();
    assert_eq!(videos(&store, Scope::All).len(), 2);
    assert_eq!(videos(&store, Scope::Channel(A.into()))[0].id, live.id);

    let mut query = FeedQuery::new(Scope::All);
    query.hide_watched = true;
    assert_eq!(store.feed(&query, NOW).unwrap()[0].id, plain.id);
    query.scope = Scope::WatchLater;
    query.tab = Tab::Shorts;
    query.search = "ALPHA video".into();
    assert_eq!(store.feed(&query, NOW).unwrap()[0].id, short.id);
    query.tab = Tab::Live;
    assert!(store.feed(&query, NOW).unwrap().is_empty());
    assert_eq!(videos(&store, Scope::Hidden)[0].id, short.id);
    assert_eq!(videos(&store, Scope::Watched).len(), 2);
    store.set_hidden(&short.id, false, NOW).unwrap();
    assert!(videos(&store, Scope::Hidden).is_empty());
    assert_eq!(
        videos(&store, Scope::WatchLater)[0].watched_at,
        Some(NOW - 2)
    );
    assert_eq!(videos(&store, Scope::All).len(), 3);
}

#[test]
fn favourite_channels_combine_followed_feeds_and_keep_sync_times() {
    let (store, category, list) = store_with_list();
    let another = store.create_list(category, "Another").unwrap();
    store.add_channel(another, &channel(A, "Alpha")).unwrap();
    store.add_channel(list, &channel(B, "Beta")).unwrap();
    store.add_channel(list, &channel(C, "Gamma")).unwrap();
    let plain = video(1, None);
    let watched = video(2, None);
    let hidden = video(3, None);
    let listed = video(4, None);
    store
        .upsert_videos(A, &[plain.clone(), watched.clone()], Origin::Rss, NOW)
        .unwrap();
    store
        .upsert_videos(B, &[hidden.clone(), video(5, None)], Origin::Rss, NOW)
        .unwrap();
    store
        .upsert_videos(C, std::slice::from_ref(&listed), Origin::Rss, NOW)
        .unwrap();
    store.set_watched(&watched.id, true, NOW).unwrap();
    store.set_hidden(&hidden.id, true, NOW).unwrap();
    store
        .set_tags(&TagTarget::Channel(A.into()), &["Alpha tag".into()])
        .unwrap();
    store.set_favorite_channel(A, true, NOW - 1).unwrap();
    store.set_favorite_channel(B, true, NOW).unwrap();
    store.set_popular_at(A, Some(NOW - DAY)).unwrap();
    store.set_history_at(A, Some(NOW)).unwrap();

    assert_eq!(store.channels_in(&Scope::All).unwrap().len(), 3);
    assert_eq!(videos(&store, Scope::FavoriteChannels).len(), 3);
    store.remove_channel(list, A).unwrap();
    store.delete_list(another).unwrap();
    assert_eq!(videos(&store, Scope::FavoriteChannels).len(), 3);
    assert_eq!(videos(&store, Scope::All).len(), 4);
    assert_eq!(videos(&store, Scope::Category(category)).len(), 2);
    assert_eq!(store.channels_in(&Scope::FavoriteVideos).unwrap().len(), 3);
    let favourites = store.channels_in(&Scope::FavoriteChannels).unwrap();
    assert_eq!(favourites.len(), 2);
    assert_eq!(favourites[0].id, A);
    assert_eq!(favourites[0].favorite_at, Some(NOW - 1));
    assert_eq!(favourites[1].id, B);
    assert_eq!(
        store.channels_in(&Scope::Channel(A.into())).unwrap(),
        favourites[..1]
    );
    assert_eq!(
        store.channel_sync(A).unwrap(),
        ChannelSync {
            popular_at: Some(NOW - DAY),
            history_at: Some(NOW),
        }
    );
    let mut query = FeedQuery::new(Scope::FavoriteChannels);
    query.hide_watched = true;
    let visible = store.feed(&query, NOW).unwrap();
    assert_eq!(visible.len(), 2);
    assert_eq!(visible[0].id, plain.id);
    assert_eq!(visible[1].channel_id, B);

    store.set_favorite_channel(A, false, NOW).unwrap();
    assert_eq!(store.channel_sync(A).unwrap(), ChannelSync::default());
    assert!(
        store
            .channels_in(&Scope::Channel(A.into()))
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        store.set_watched(&plain.id, true, NOW),
        Err(Error::NotFound)
    ));
    assert_eq!(videos(&store, Scope::Watched)[0].id, watched.id);
    assert_eq!(store.tags().unwrap()[0].name, "Alpha tag");
    store.clear_history().unwrap();
    assert!(matches!(store.channel_sync(A), Err(Error::NotFound)));
    assert!(store.tags().unwrap().is_empty());
    store.set_favorite_channel(B, false, NOW).unwrap();
    assert!(
        store
            .channels_in(&Scope::FavoriteChannels)
            .unwrap()
            .is_empty()
    );
    assert_eq!(videos(&store, Scope::All).len(), 2);
}

#[test]
fn favourite_videos_survive_unfollowing_and_can_keep_a_channel_to_star_again() {
    let (store, _, list) = store_with_list();
    let favourite = video(1, None);
    let hidden = video(2, Some(VideoKind::Short));
    store
        .upsert_videos(
            A,
            &[favourite.clone(), hidden.clone()],
            Origin::Api,
            NOW - 31 * DAY,
        )
        .unwrap();
    store.set_favorite_video(&favourite.id, true, NOW).unwrap();
    store.set_favorite_video(&hidden.id, true, NOW - 1).unwrap();
    store.set_watched(&hidden.id, true, NOW).unwrap();
    store.set_hidden(&hidden.id, true, NOW).unwrap();
    store.remove_channel(list, A).unwrap();
    store.purge_stale_api_data(NOW).unwrap();
    store
        .remove_missing(std::slice::from_ref(&favourite.id))
        .unwrap();
    assert!(store.channels_in(&Scope::All).unwrap().is_empty());

    let mut query = FeedQuery::new(Scope::FavoriteVideos);
    query.hide_watched = true;
    assert_eq!(store.feed(&query, NOW).unwrap().len(), 2);
    query.tab = Tab::Shorts;
    let shorts = store.feed(&query, NOW).unwrap();
    assert_eq!(shorts.len(), 1);
    assert_eq!(shorts[0].id, hidden.id);
    assert_eq!(shorts[0].favorite_at, Some(NOW - 1));

    store.set_favorite_channel(A, true, NOW).unwrap();
    assert_eq!(store.channels_in(&Scope::All).unwrap()[0].id, A);
    assert_eq!(videos(&store, Scope::FavoriteChannels)[0].id, favourite.id);
    store.set_favorite_channel(A, false, NOW).unwrap();
    store.set_favorite_video(&hidden.id, false, NOW).unwrap();
    assert_eq!(videos(&store, Scope::Hidden)[0].id, hidden.id);
    store.set_hidden(&hidden.id, false, NOW).unwrap();
    store.set_watched(&hidden.id, false, NOW).unwrap();
    assert_eq!(videos(&store, Scope::FavoriteVideos).len(), 1);
    store.set_favorite_video(&favourite.id, false, NOW).unwrap();
    assert!(matches!(store.channel_sync(A), Err(Error::NotFound)));
    assert!(videos(&store, Scope::FavoriteVideos).is_empty());
}

#[test]
fn tag_feed_matches_channels_and_videos_once_and_uses_normal_filters() {
    let (store, _, list) = store_with_list();
    store.add_channel(list, &channel(B, "Beta")).unwrap();
    store.add_channel(list, &channel(C, "Gamma")).unwrap();
    let both = video(1, None);
    let hidden = video(2, None);
    let watched = video(3, None);
    let direct = video(4, None);
    let unfollowed = video(5, None);
    store
        .upsert_videos(
            A,
            &[both.clone(), hidden.clone(), watched.clone()],
            Origin::Rss,
            NOW,
        )
        .unwrap();
    store
        .upsert_videos(
            B,
            std::slice::from_ref(&direct),
            Origin::Api,
            NOW - 31 * DAY,
        )
        .unwrap();
    store
        .upsert_videos(C, std::slice::from_ref(&unfollowed), Origin::Rss, NOW)
        .unwrap();
    for target in [
        TagTarget::Channel(A.into()),
        TagTarget::Video(both.id.clone()),
        TagTarget::Video(direct.id.clone()),
    ] {
        store.set_tags(&target, &["Rust".into()]).unwrap();
    }
    store
        .set_tags(
            &TagTarget::Channel(C.into()),
            &["Rust".into(), "Solo".into()],
        )
        .unwrap();
    store.set_hidden(&hidden.id, true, NOW).unwrap();
    store.set_watched(&watched.id, true, NOW).unwrap();
    store.set_watched(&unfollowed.id, true, NOW).unwrap();
    store.remove_channel(list, C).unwrap();
    store.set_channel_lists(B, &[]).unwrap();
    store.purge_stale_api_data(NOW).unwrap();
    store
        .remove_missing(std::slice::from_ref(&direct.id))
        .unwrap();

    let rust = store
        .tags()
        .unwrap()
        .into_iter()
        .find(|tag| tag.name == "Rust")
        .unwrap();
    let scope = Scope::Tag(rust.id);
    let tagged_channels = store.channels_in(&scope).unwrap();
    assert_eq!(tagged_channels.len(), 1);
    assert_eq!(tagged_channels[0].id, A);
    let ids = |videos: Vec<Video>| videos.into_iter().map(|video| video.id).collect::<Vec<_>>();
    assert_eq!(
        ids(videos(&store, scope.clone())),
        [
            both.id.clone(),
            watched.id,
            direct.id.clone(),
            unfollowed.id.clone()
        ]
    );
    let mut query = FeedQuery::new(scope);
    query.hide_watched = true;
    assert_eq!(ids(store.feed(&query, NOW).unwrap()), [both.id, direct.id]);

    store.set_watched(&unfollowed.id, false, NOW).unwrap();
    assert!(matches!(store.channel_sync(C), Err(Error::NotFound)));
    assert_eq!(
        store.tags().unwrap().as_slice(),
        &[Tag {
            channels: 1,
            ..rust
        }]
    );
}

#[test]
fn watched_history_limits_before_search_or_tab_and_clears_all_marks_of_its_kind() {
    let (store, _, _) = store_with_list();
    let mut batch: Vec<_> = (1..=101).map(|i| video(i, None)).collect();
    batch[0].kind = Some(VideoKind::Short);
    batch[0].title = "needle".into();
    store.upsert_videos(A, &batch, Origin::Rss, NOW).unwrap();
    for (index, video) in batch.iter().enumerate() {
        store.set_watched(&video.id, true, index as i64).unwrap();
    }
    store.set_later(&batch[0].id, true, NOW).unwrap();
    let mut query = FeedQuery::new(Scope::Watched);
    query.sort = Sort::Trending;
    query.hide_watched = true;
    let history = store.feed(&query, NOW).unwrap();
    assert_eq!(history.len(), 100);
    assert_eq!(history[0].id, batch[100].id);
    assert_eq!(history[99].id, batch[1].id);
    query.search = "needle".into();
    assert!(store.feed(&query, NOW).unwrap().is_empty());
    query.search.clear();
    query.tab = Tab::Shorts;
    assert!(store.feed(&query, NOW).unwrap().is_empty());

    store.clear_history().unwrap();
    assert!(videos(&store, Scope::Watched).is_empty());
    assert_eq!(videos(&store, Scope::All).len(), 101);
    assert!(videos(&store, Scope::WatchLater)[0].watched_at.is_none());
}

#[test]
fn last_membership_and_last_mark_cleanup_orphans() {
    let (store, category, list) = store_with_list();
    let other_category = store.create_category("Other").unwrap();
    let another = store.create_list(other_category, "Another").unwrap();
    store.add_channel(another, &channel(A, "Álpha")).unwrap();
    store.add_channel(another, &channel(B, "Beta")).unwrap();
    store.add_channel(list, &channel(C, "C")).unwrap();

    let marked = video(1, None);
    let unmarked = video(2, None);
    store
        .upsert_videos(A, &[marked.clone(), unmarked.clone()], Origin::Rss, NOW)
        .unwrap();
    store
        .upsert_videos(B, &[video(3, None)], Origin::Rss, NOW)
        .unwrap();
    store
        .upsert_videos(C, &[video(4, None)], Origin::Rss, NOW)
        .unwrap();
    store.set_watched(&marked.id, true, NOW).unwrap();
    store.set_later(&marked.id, true, NOW).unwrap();

    store.remove_channel(list, A).unwrap();
    assert_eq!(videos(&store, Scope::Channel(A.into())).len(), 2);
    store.delete_list(another).unwrap();
    assert!(matches!(store.channel_sync(B), Err(Error::NotFound)));
    assert!(matches!(
        store.set_hidden(&unmarked.id, true, NOW),
        Err(Error::NotFound)
    ));
    assert!(
        store
            .channels_in(&Scope::Channel(A.into()))
            .unwrap()
            .is_empty()
    );
    assert_eq!(videos(&store, Scope::Channel(A.into())).len(), 1);
    assert_eq!(videos(&store, Scope::Watched).len(), 1);
    assert_eq!(
        store
            .upsert_videos(A, &[unmarked], Origin::Rss, NOW)
            .unwrap(),
        0
    );

    store.clear_history().unwrap();
    assert_eq!(videos(&store, Scope::WatchLater).len(), 1);
    store.set_later(&marked.id, false, NOW).unwrap();
    assert!(matches!(store.channel_sync(A), Err(Error::NotFound)));

    store.delete_category(category).unwrap();
    assert!(matches!(store.channel_sync(C), Err(Error::NotFound)));
    assert!(videos(&store, Scope::All).is_empty());

    let empty_list = store.create_list(other_category, "Empty").unwrap();
    store.add_channel(empty_list, &channel(C, "C")).unwrap();
    store.set_channel_lists(C, &[]).unwrap();
    assert!(matches!(store.channel_sync(C), Err(Error::NotFound)));
}

#[test]
fn a_channel_that_comes_back_is_read_from_the_start() {
    let (store, _, list) = store_with_list();
    let marked = video(1, None);
    store.add_channel(list, &channel(A, "A")).unwrap();
    store
        .upsert_videos(A, &[marked.clone(), video(2, None)], Origin::Rss, NOW)
        .unwrap();
    store.set_watched(&marked.id, true, NOW).unwrap();
    let read = ChannelSync {
        popular_at: Some(NOW),
        history_at: Some(NOW),
    };
    for by_list in [false, true] {
        store.set_channel_sync(A, read).unwrap();
        // Changing its lists without dropping it from all keeps what was read.
        store.set_channel_lists(A, &[list]).unwrap();
        assert_eq!(store.channel_sync(A).unwrap(), read);
        if by_list {
            store.delete_list(list).unwrap();
        } else {
            store.remove_channel(list, A).unwrap();
        }
        assert_eq!(store.channel_sync(A).unwrap(), ChannelSync::default());
        if !by_list {
            store.add_channel(list, &channel(A, "A")).unwrap();
        }
    }
}

#[test]
fn upserts_preserve_unknown_fields_and_roll_back_invalid_batches() {
    let (store, _, _) = store_with_list();
    let mut short = video(1, Some(VideoKind::Short));
    short.views = Some(u64::MAX);
    short.duration = Some(5);
    assert_eq!(
        store
            .upsert_videos(A, &[short], Origin::Api, NOW - 1)
            .unwrap(),
        1
    );
    store.set_hidden("00000000001", true, NOW).unwrap();

    assert_eq!(
        store
            .upsert_videos(A, &[video(1, None), video(2, None)], Origin::Rss, NOW)
            .unwrap(),
        1
    );
    let saved = &videos(&store, Scope::Hidden)[0];
    assert_eq!(
        (saved.kind, saved.views, saved.views_at, saved.duration),
        (VideoKind::Short, Some(u64::MAX), NOW - 1, Some(5))
    );
    assert_eq!(videos(&store, Scope::All)[0].kind, VideoKind::Video);

    let mut updated = video(1, Some(VideoKind::Live));
    updated.views = Some(0);
    store
        .upsert_videos(A, &[updated], Origin::Rss, NOW)
        .unwrap();
    let saved = &videos(&store, Scope::Hidden)[0];
    assert_eq!(
        (saved.kind, saved.views, saved.views_at, saved.duration),
        (VideoKind::Live, Some(0), NOW, Some(5))
    );

    let mut invalid = video(4, None);
    invalid.id = "invalid".into();
    assert!(matches!(
        store.upsert_videos(A, &[video(3, None), invalid], Origin::Api, NOW),
        Err(Error::BadInput(_))
    ));
    assert_eq!(videos(&store, Scope::All).len(), 1);
}

#[test]
fn source_aging_and_missing_items_respect_marks_and_rss() {
    let (store, _, list) = store_with_list();
    store.add_channel(list, &channel(B, "Beta")).unwrap();
    let sync = ChannelSync {
        popular_at: Some(NOW - DAY),
        history_at: Some(NOW - 2 * DAY),
    };
    store.set_channel_sync(A, sync).unwrap();
    assert_eq!(store.channel_sync(A).unwrap(), sync);
    store
        .set_channel_sync(
            A,
            ChannelSync {
                history_at: None,
                ..sync
            },
        )
        .unwrap();
    assert_eq!(store.channel_sync(A).unwrap().history_at, None);

    let fresh = video(1, None);
    let stale = video(2, None);
    let rss_after_api = video(3, None);
    let mut marked = video(4, None);
    marked.views = Some(7);
    marked.duration = Some(60);
    let mut no_api = video(5, None);
    no_api.views = Some(5);
    let cutoff = video(6, None);
    let orphan = video(7, None);
    store
        .upsert_videos(A, std::slice::from_ref(&fresh), Origin::Api, NOW - 7 * DAY)
        .unwrap();
    store
        .upsert_videos(A, std::slice::from_ref(&fresh), Origin::Api, NOW - 8 * DAY)
        .unwrap();
    store
        .upsert_videos(
            A,
            &[stale.clone(), rss_after_api.clone(), marked.clone()],
            Origin::Api,
            NOW - 31 * DAY,
        )
        .unwrap();
    store
        .upsert_videos(
            A,
            &[rss_after_api.clone(), no_api.clone()],
            Origin::Rss,
            NOW - 2 * DAY,
        )
        .unwrap();
    store
        .upsert_videos(
            A,
            std::slice::from_ref(&cutoff),
            Origin::Api,
            NOW - 30 * DAY,
        )
        .unwrap();
    store
        .upsert_videos(B, std::slice::from_ref(&orphan), Origin::Rss, NOW)
        .unwrap();
    store.set_hidden(&orphan.id, true, NOW).unwrap();
    store.remove_channel(list, B).unwrap();
    store.set_watched(&marked.id, true, NOW).unwrap();

    assert_eq!(
        store.videos_needing_details(NOW, 4).unwrap(),
        [
            no_api.id.as_str(),
            stale.id.as_str(),
            rss_after_api.id.as_str(),
            marked.id.as_str()
        ]
    );
    assert!(store.videos_needing_details(NOW, 0).unwrap().is_empty());
    store.purge_stale_api_data(NOW).unwrap();
    assert!(matches!(
        store.set_hidden(&stale.id, false, NOW),
        Err(Error::NotFound)
    ));
    assert_eq!(videos(&store, Scope::All).len(), 5);
    let kept = &videos(&store, Scope::Watched)[0];
    assert_eq!((kept.views, kept.duration), (None, None));

    store
        .remove_missing(&[
            marked.id.clone(),
            rss_after_api.id.clone(),
            rss_after_api.id.clone(),
        ])
        .unwrap();
    assert_eq!(videos(&store, Scope::Watched)[0].id, marked.id);
    assert!(matches!(
        store.set_hidden(&rss_after_api.id, false, NOW),
        Err(Error::NotFound)
    ));
    assert_eq!(videos(&store, Scope::All).len(), 4);

    // Views that came from RSS stay.
    store.purge_stale_api_data(NOW + 31 * DAY).unwrap();
    let from_rss = videos(&store, Scope::All);
    assert!(from_rss.iter().any(|video| video.views == Some(5)));
}

#[test]
fn poisoned_mutex_recovers_and_settings_can_be_removed() {
    let store = Store::open_in_memory().unwrap();
    let result = std::panic::catch_unwind(|| {
        let _lock = store.lock();
        panic!("poisoned for test");
    });
    assert!(result.is_err());
    let key = "quoted ' key";
    assert!(store.setting(key).unwrap().is_none());
    store.set_setting(key, Some("value")).unwrap();
    store.set_setting(key, Some("updated")).unwrap();
    assert_eq!(store.setting(key).unwrap().as_deref(), Some("updated"));
    store.set_setting(key, None).unwrap();
    assert!(store.setting(key).unwrap().is_none());
}

fn channel_lists(store: &Store) -> Vec<(i64, usize)> {
    let library = store.library().unwrap();
    let mut lists: Vec<_> = library
        .iter()
        .flat_map(|category| &category.lists)
        .map(|list| (list.id, list.channels.len()))
        .collect();
    lists.sort_unstable();
    lists
}

#[test]
fn moving_a_channel_keeps_its_videos_marks_and_sync_times() {
    let (store, category, from) = store_with_list();
    let to = store.create_list(category, "Other").unwrap();
    store
        .upsert_videos(A, &[video(1, None)], Origin::Rss, NOW)
        .unwrap();
    store.set_watched("00000000001", true, NOW).unwrap();
    store
        .upsert_videos(A, &[video(2, None)], Origin::Rss, NOW)
        .unwrap();
    let sync = ChannelSync {
        popular_at: Some(1),
        history_at: Some(2),
    };
    store.set_channel_sync(A, sync).unwrap();
    let before = videos(&store, Scope::All);

    assert!(store.transfer_channel(A, from, to, Transfer::Move).unwrap());

    assert_eq!(channel_lists(&store), [(from, 0), (to, 1)]);
    assert_eq!(videos(&store, Scope::All), before);
    assert_eq!(videos(&store, Scope::Watched).len(), 1);
    assert_eq!(store.channel_sync(A).unwrap(), sync);
}

#[test]
fn copying_a_channel_links_it_to_both_lists_once() {
    let (store, category, from) = store_with_list();
    let to = store.create_list(category, "Other").unwrap();
    assert!(store.transfer_channel(A, from, to, Transfer::Copy).unwrap());
    assert_eq!(channel_lists(&store), [(from, 1), (to, 1)]);
    // The target already has it: a copy changes nothing.
    assert!(!store.transfer_channel(A, from, to, Transfer::Copy).unwrap());
    assert_eq!(channel_lists(&store), [(from, 1), (to, 1)]);
    // A move then only takes it out of the source.
    assert!(store.transfer_channel(A, from, to, Transfer::Move).unwrap());
    assert_eq!(channel_lists(&store), [(from, 0), (to, 1)]);
}

#[test]
fn transferring_a_channel_to_its_own_list_does_nothing() {
    let (store, _, list) = store_with_list();
    for transfer in [Transfer::Move, Transfer::Copy] {
        assert!(!store.transfer_channel(A, list, list, transfer).unwrap());
    }
    assert_eq!(channel_lists(&store), [(list, 1)]);
}

#[test]
fn a_transfer_with_something_missing_changes_nothing() {
    let (store, category, from) = store_with_list();
    let empty = store.create_list(category, "Other").unwrap();
    for transfer in [Transfer::Move, Transfer::Copy] {
        for (channel, from, to) in [
            (A, empty, from),
            (B, from, empty),
            (A, from, 999),
            (A, 999, empty),
        ] {
            assert!(matches!(
                store.transfer_channel(channel, from, to, transfer),
                Err(Error::NotFound)
            ));
        }
    }
    assert_eq!(channel_lists(&store), [(from, 1), (empty, 0)]);
}
