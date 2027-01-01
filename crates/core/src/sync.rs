//! Keeps stored channels up to date.

use crate::{
    http::Http,
    store::Origin,
    youtube::{api, rss},
    *,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

#[derive(Debug)]
pub struct Failure {
    /// Channel title.
    pub channel: String,
    pub error: Error,
}

#[derive(Debug, Default)]
pub struct RefreshReport {
    pub new_videos: usize,
    pub failures: Vec<Failure>,
    /// A problem with the API key or quota. The RSS part still ran.
    pub api_error: Option<Error>,
}

const WORKERS: usize = 8;
const DAY: i64 = 86_400;
const FEED_SIZE: usize = 15;
const DETAIL_CALLS: usize = 100;
const DETAILS_PER_CALL: usize = 50;
/// Far beyond any real channel; only guards against an endless chain of pages.
const MAX_PAGES: usize = 2_000;
/// History listings carry no views or duration. Storing them as already a bit
/// stale makes `videos_needing_details` pick them up, and still lets the purge
/// drop them in time if that never happens.
const HISTORY_AGE: i64 = 8 * DAY;

/// Refreshes the channels in parallel. `progress(done, total)` is called from
/// worker threads. One failing channel never stops the others.
pub fn refresh(
    http: &dyn Http,
    store: &Store,
    channels: &[Channel],
    api_key: Option<&str>,
    now: i64,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> RefreshReport {
    let total = channels.len();
    let next = AtomicUsize::new(0);
    // Progress is reported under the same lock, so it can never go backwards.
    let done = Mutex::new(0);
    let report = Mutex::new(RefreshReport::default());

    std::thread::scope(|scope| {
        for _ in 0..WORKERS.min(total) {
            scope.spawn(|| {
                while let Some(channel) = channels.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut new_videos = 0;
                    let result = read_feeds(http, store, &channel.id, now, &mut new_videos);
                    {
                        let mut report = report.lock().unwrap_or_else(PoisonError::into_inner);
                        report.new_videos += new_videos;
                        if let Err(error) = result
                            && !was_removed(store, channel, &error)
                        {
                            report.failures.push(Failure {
                                channel: channel.title.clone(),
                                error,
                            });
                        }
                    }
                    let mut done = done.lock().unwrap_or_else(PoisonError::into_inner);
                    *done += 1;
                    // With a key, the last step is only reported after the API work.
                    if *done < total || api_key.is_none() {
                        progress(*done, total);
                    }
                }
            });
        }
    });

    let mut report = report.into_inner().unwrap_or_else(PoisonError::into_inner);
    if let Some(key) = api_key
        && let Err(error) = read_api(http, store, channels, key, now, &mut report)
    {
        report.api_error = Some(error);
    }
    if let Err(error) = store.purge_stale_api_data(now) {
        report.api_error.get_or_insert(error);
    }
    if api_key.is_some() || total == 0 {
        progress(total, total);
    }
    report
}

/// `None` when the feed does not exist.
fn fetch(http: &dyn Http, query: &str, id: &str) -> Result<Option<Vec<VideoInfo>>> {
    let response = http.get(&rss::url(query, id), &[])?;
    if response.status == 404 {
        return Ok(None);
    }
    Ok(Some(rss::parse(&response.ok()?.text())?.videos))
}

fn with_kind(mut videos: Vec<VideoInfo>, kind: VideoKind) -> Vec<VideoInfo> {
    for video in &mut videos {
        video.kind = Some(kind);
    }
    videos
}

/// The keyless part for one channel. Fails only when nothing could be read.
fn read_feeds(
    http: &dyn Http,
    store: &Store,
    channel: &str,
    now: i64,
    new_videos: &mut usize,
) -> Result<()> {
    if !is_channel_id(channel) {
        return Err(Error::BadInput(channel.to_owned()));
    }
    let suffix = &channel[2..];
    let sync = store.channel_sync(channel)?;
    let mut save = |videos: &[VideoInfo]| -> Result<usize> {
        let added = store.upsert_videos(channel, videos, Origin::Rss, now)?;
        *new_videos += added;
        Ok(added)
    };

    let mut read = false;
    let mut need_fallback = false;
    for (prefix, kind) in [
        ("UULF", VideoKind::Video),
        ("UUSH", VideoKind::Short),
        ("UULV", VideoKind::Live),
    ] {
        match fetch(http, "playlist_id", &format!("{prefix}{suffix}")) {
            Ok(Some(videos)) => {
                read = true;
                let added = save(&with_kind(videos, kind))?;
                // A full feed of unknown videos means some slipped past in between.
                if kind == VideoKind::Video && added == FEED_SIZE {
                    store.set_history_at(channel, None)?;
                }
            }
            // The channel feed also covers channels without normal videos.
            Ok(None) => need_fallback |= kind == VideoKind::Video,
            Err(_) => need_fallback = true,
        }
    }
    if need_fallback {
        match fetch(http, "channel_id", channel) {
            Ok(Some(videos)) => {
                save(&videos)?;
            }
            Ok(None) if !read => return Err(Error::NotFound),
            Err(error) if !read => return Err(error),
            _ => {}
        }
    }

    if sync
        .popular_at
        .is_none_or(|at| now.saturating_sub(at) > DAY)
    {
        let mut answered = false;
        for (prefix, kind) in [("UULP", VideoKind::Video), ("UUPS", VideoKind::Short)] {
            if let Ok(videos) = fetch(http, "playlist_id", &format!("{prefix}{suffix}")) {
                answered = true;
                if let Some(videos) = videos {
                    save(&with_kind(videos, kind))?;
                }
            }
        }
        if answered {
            store.set_popular_at(channel, Some(now))?;
        }
    }
    Ok(())
}

/// Stops at the first problem with the key or the quota.
fn read_api(
    http: &dyn Http,
    store: &Store,
    channels: &[Channel],
    key: &str,
    now: i64,
    report: &mut RefreshReport,
) -> Result<()> {
    for channel in channels.iter().filter(|c| is_channel_id(&c.id)) {
        match read_history(http, store, &channel.id, key, now, &mut report.new_videos) {
            Ok(()) => {}
            Err(error @ (Error::Quota | Error::InvalidKey)) => return Err(error),
            Err(error) => {
                if !was_removed(store, channel, &error)
                    && !report.failures.iter().any(|f| f.channel == channel.title)
                {
                    report.failures.push(Failure {
                        channel: channel.title.clone(),
                        error,
                    });
                }
            }
        }
    }
    read_details(http, store, key, now)
}

fn read_history(
    http: &dyn Http,
    store: &Store,
    channel: &str,
    key: &str,
    now: i64,
    new_videos: &mut usize,
) -> Result<()> {
    let sync = store.channel_sync(channel)?;
    if sync.history_at.is_some() {
        return Ok(());
    }
    let suffix = &channel[2..];
    // `false` when the playlist does not exist.
    let mut read = |prefix: &str, kind: Option<VideoKind>| -> Result<bool> {
        let playlist = format!("{prefix}{suffix}");
        let mut token: Option<String> = None;
        let mut seen = HashSet::new();
        loop {
            let mut page = match api::playlist_page(http, &playlist, token.as_deref(), key) {
                Err(Error::NotFound) if token.is_none() => return Ok(false),
                page => page?,
            };
            for video in &mut page.videos {
                video.kind = kind;
            }
            *new_videos +=
                store.upsert_videos(channel, &page.videos, Origin::Api, now - HISTORY_AGE)?;
            let Some(next) = page.next else {
                return Ok(true);
            };
            if seen.len() >= MAX_PAGES || !seen.insert(next.clone()) {
                return Err(Error::Format("endless playlist pages".into()));
            }
            token = Some(next);
        }
    };

    let has_videos = read("UULF", Some(VideoKind::Video))?;
    read("UUSH", Some(VideoKind::Short))?;
    read("UULV", Some(VideoKind::Live))?;
    if !has_videos {
        read("UU", None)?;
    }
    store.set_history_at(channel, Some(now))
}

fn read_details(http: &dyn Http, store: &Store, key: &str, now: i64) -> Result<()> {
    let ids = store.videos_needing_details(now, DETAIL_CALLS * DETAILS_PER_CALL)?;
    for batch in ids.chunks(DETAILS_PER_CALL) {
        let mut returned = HashSet::new();
        let mut by_channel: HashMap<String, Vec<VideoInfo>> = HashMap::new();
        for (channel, video) in api::details(http, batch, key)? {
            returned.insert(video.id.clone());
            by_channel.entry(channel).or_default().push(video);
        }
        for (channel, videos) in by_channel {
            gone_is_fine(store.upsert_videos(&channel, &videos, Origin::Api, now))?;
        }
        let missing: Vec<String> = batch
            .iter()
            .filter(|id| !returned.contains(*id))
            .cloned()
            .collect();
        gone_is_fine(store.remove_missing(&missing))?;
        store.set_details_read(batch, now)?;
    }
    Ok(())
}

/// Whether the failure only means that the user removed the channel meanwhile.
fn was_removed(store: &Store, channel: &Channel, error: &Error) -> bool {
    matches!(error, Error::NotFound)
        && matches!(store.channel_sync(&channel.id), Err(Error::NotFound))
}

/// The user can remove channels while a refresh is running.
fn gone_is_fine<T>(result: Result<T>) -> Result<()> {
    match result {
        Ok(_) | Err(Error::NotFound) => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        http::fake::FakeHttp,
        store::ChannelSync,
        youtube::{api::tests::error_body, rss::tests::feed},
    };

    const NOW: i64 = 1_800_000_000;
    const SUFFIX: &str = "sBjURrPoezykLs9EqgamOA";
    const ID: &str = "UCsBjURrPoezykLs9EqgamOA";

    fn setup(count: usize) -> (Store, Vec<Channel>) {
        let store = Store::open_in_memory().unwrap();
        let category = store.create_category("C").unwrap();
        let list = store.create_list(category, "L").unwrap();
        for index in 0..count {
            let id = if index == 0 {
                ID.to_owned()
            } else {
                format!("UC{index:022}")
            };
            let info = ChannelInfo {
                id,
                title: format!("Channel {index:02}"),
                handle: None,
                avatar_url: None,
            };
            store.add_channel(list, &info).unwrap();
        }
        let channels = store.channels_in(&Scope::All).unwrap();
        (store, channels)
    }

    fn run(
        http: &dyn Http,
        store: &Store,
        channels: &[Channel],
        key: Option<&str>,
    ) -> RefreshReport {
        refresh(http, store, channels, key, NOW, &|_, _| {})
    }

    fn videos(store: &Store) -> Vec<Video> {
        let mut videos = store.feed(&FeedQuery::new(Scope::All), NOW).unwrap();
        videos.sort_by(|a, b| a.id.cmp(&b.id));
        videos
    }

    fn kinds(store: &Store) -> Vec<(String, VideoKind)> {
        videos(store).into_iter().map(|v| (v.id, v.kind)).collect()
    }

    /// The playlist or channel a feed or API request is about.
    fn source(url: &str) -> &str {
        let (_, rest) = url
            .split_once("playlist_id=")
            .or_else(|| url.split_once("playlistId="))
            .or_else(|| url.split_once("channel_id="))
            .unwrap_or_default();
        rest.split('&').next().unwrap()
    }

    fn one(id: &str) -> (u16, String) {
        (200, feed(&[(id, false, Some(5))]))
    }

    fn missing() -> (u16, String) {
        (404, String::new())
    }

    fn requested<F>(http: &FakeHttp<F>, part: &str) -> usize {
        let requests = http.requests.lock().unwrap();
        requests.iter().filter(|url| url.contains(part)).count()
    }

    #[test]
    fn typed_feeds_give_the_kinds() {
        let (store, channels) = setup(1);
        let http = FakeHttp::new(|url| match source(url).strip_suffix(SUFFIX) {
            Some("UULF") => one("vvvvvvvvvvv"),
            Some("UUSH") => one("sssssssssss"),
            Some("UULV") => one("lllllllllll"),
            Some("UULP") => one("ppppppppppp"),
            Some("UUPS") => one("qqqqqqqqqqq"),
            _ => (500, String::new()),
        });
        let report = run(&http, &store, &channels, None);
        assert!(report.failures.is_empty() && report.api_error.is_none());
        assert_eq!(report.new_videos, 5);
        use VideoKind::{Live, Short, Video};
        let expected = [
            ("lllllllllll", Live),
            ("ppppppppppp", Video),
            ("qqqqqqqqqqq", Short),
            ("sssssssssss", Short),
            ("vvvvvvvvvvv", Video),
        ]
        .map(|(id, kind)| (id.to_owned(), kind));
        assert_eq!(kinds(&store), expected);
        assert_eq!(http.requests.lock().unwrap().len(), 5);
        assert_eq!(store.channel_sync(ID).unwrap().popular_at, Some(NOW));
    }

    #[test]
    fn channel_feed_covers_missing_and_failing_typed_feeds() {
        for (failing, status) in [("UULF", 404), ("UULF", 500), ("UUSH", 503), ("UULV", 500)] {
            let (store, channels) = setup(1);
            let http = FakeHttp::new(move |url| {
                if url.contains("channel_id=") {
                    (
                        200,
                        feed(&[("fffffffffff", false, None), ("sssssssssss", true, None)]),
                    )
                } else if source(url) == format!("{failing}{SUFFIX}") {
                    (status, String::new())
                } else if source(url).starts_with("UULF") {
                    one("vvvvvvvvvvv")
                } else {
                    missing()
                }
            });
            let report = run(&http, &store, &channels, None);
            assert!(report.failures.is_empty(), "{failing} {status}");
            assert_eq!(requested(&http, "channel_id="), 1, "{failing} {status}");
            let kinds = kinds(&store);
            assert!(kinds.contains(&("sssssssssss".into(), VideoKind::Short)));
            assert!(kinds.contains(&("fffffffffff".into(), VideoKind::Video)));
        }
    }

    #[test]
    fn absent_shorts_and_live_need_no_fallback() {
        let (store, channels) = setup(1);
        let http = FakeHttp::new(|url| {
            if source(url).starts_with("UULF") {
                one("vvvvvvvvvvv")
            } else {
                missing()
            }
        });
        assert!(run(&http, &store, &channels, None).failures.is_empty());
        assert_eq!(requested(&http, "channel_id="), 0);
    }

    #[test]
    fn a_channel_fails_only_when_nothing_could_be_read() {
        let (store, channels) = setup(3);
        let http = FakeHttp::new(|url| {
            let source = source(url);
            if source.ends_with(SUFFIX) {
                missing()
            } else if source.ends_with('1') {
                (500, String::new())
            } else if source.starts_with("UUSH") {
                one("sssssssssss")
            } else {
                (200, "<broken".into())
            }
        });
        let report = run(&http, &store, &channels, None);
        assert_eq!(report.new_videos, 1);
        let mut failures: Vec<_> = report
            .failures
            .iter()
            .map(|f| (f.channel.as_str(), f.error.to_string()))
            .collect();
        failures.sort();
        assert_eq!(
            failures,
            [
                ("Channel 00", Error::NotFound.to_string()),
                ("Channel 01", Error::Http(500).to_string()),
            ]
        );
    }

    #[test]
    fn popular_feeds_run_once_a_day_and_need_an_answer() {
        let (store, channels) = setup(1);
        let at = |popular_at| {
            let sync = ChannelSync {
                popular_at: Some(popular_at),
                history_at: None,
            };
            store.set_channel_sync(ID, sync).unwrap();
        };
        let up = FakeHttp::new(|_| missing());
        at(NOW - DAY);
        run(&up, &store, &channels, None);
        assert_eq!(requested(&up, "UULP") + requested(&up, "UUPS"), 0);

        let answer = |url: &str| {
            if source(url).starts_with("UULP") || source(url).starts_with("UUPS") {
                (500, String::new())
            } else {
                one("vvvvvvvvvvv")
            }
        };
        at(NOW - DAY - 1);
        let down = FakeHttp::new(answer);
        assert!(run(&down, &store, &channels, None).failures.is_empty());
        assert_eq!(requested(&down, "UULP") + requested(&down, "UUPS"), 2);
        assert_eq!(
            store.channel_sync(ID).unwrap().popular_at,
            Some(NOW - DAY - 1)
        );

        let half = FakeHttp::new(|url| {
            if source(url).starts_with("UUPS") {
                (500, String::new())
            } else if source(url).starts_with("UULP") {
                missing()
            } else {
                one("vvvvvvvvvvv")
            }
        });
        run(&half, &store, &channels, None);
        assert_eq!(store.channel_sync(ID).unwrap().popular_at, Some(NOW));
    }

    #[test]
    fn a_full_feed_of_new_videos_means_history_must_be_read_again() {
        for (count, expected) in [(15, None), (14, Some(1))] {
            let (store, channels) = setup(1);
            let sync = ChannelSync {
                popular_at: Some(NOW),
                history_at: Some(1),
            };
            store.set_channel_sync(ID, sync).unwrap();
            let http = FakeHttp::new(move |url| {
                let ids: Vec<String> = (0..count).map(|i| format!("video{i:06}")).collect();
                let entries: Vec<_> = ids.iter().map(|id| (id.as_str(), false, None)).collect();
                if source(url).starts_with("UULF") {
                    (200, feed(&entries))
                } else {
                    missing()
                }
            });
            assert_eq!(run(&http, &store, &channels, None).new_videos, count);
            assert_eq!(store.channel_sync(ID).unwrap().history_at, expected);
            // Nothing is new the second time, so a re-read history stays read.
            store.set_channel_sync(ID, sync).unwrap();
            run(&http, &store, &channels, None);
            assert_eq!(store.channel_sync(ID).unwrap().history_at, Some(1));
        }
    }

    #[test]
    fn a_channel_removed_during_a_refresh_is_not_a_failure() {
        let (store, channels) = setup(2);
        let lists: Vec<i64> = store.library().unwrap()[0]
            .lists
            .iter()
            .map(|list| list.id)
            .collect();
        store.remove_channel(lists[0], ID).unwrap();
        let http = FakeHttp::new(|url| {
            if url.contains("googleapis") {
                (404, String::new())
            } else {
                missing()
            }
        });
        for key in [None, Some("k")] {
            let failures = run(&http, &store, &channels, key).failures;
            // The other channel still exists, so its missing feed is reported.
            assert_eq!(failures.len(), 1, "{failures:?}");
            assert_eq!(failures[0].channel, "Channel 01");
        }
    }

    #[test]
    fn a_channel_that_left_its_lists_keeps_no_sync_times() {
        let (store, _) = setup(1);
        let list = store.library().unwrap()[0].lists[0].id;
        let video = VideoInfo {
            id: "aaaaaaaaaaa".into(),
            title: "T".into(),
            published_at: NOW,
            kind: None,
            views: None,
            duration: None,
        };
        store.upsert_videos(ID, &[video], Origin::Rss, NOW).unwrap();
        // A marked video keeps the channel's row.
        store.set_watched("aaaaaaaaaaa", true, NOW).unwrap();
        store.remove_channel(list, ID).unwrap();
        // What a refresh that is still running does.
        store.set_history_at(ID, Some(NOW)).unwrap();
        store.set_popular_at(ID, Some(NOW)).unwrap();
        let sync = store.channel_sync(ID).unwrap();
        assert_eq!((sync.history_at, sync.popular_at), (None, None));
    }

    #[test]
    fn progress_only_grows_and_ends_at_total() {
        for key in [None, Some("k")] {
            for count in [0, 1, 20] {
                let (store, channels) = setup(count);
                let http = FakeHttp::new(|url| {
                    if url.contains("googleapis") {
                        (403, error_body("quotaExceeded", ""))
                    } else {
                        missing()
                    }
                });
                let seen = Mutex::new(Vec::new());
                refresh(&http, &store, &channels, key, NOW, &|done, total| {
                    seen.lock().unwrap().push((done, total));
                });
                let seen = seen.into_inner().unwrap();
                assert!(
                    seen.windows(2).all(|pair| pair[0].0 < pair[1].0),
                    "{seen:?}"
                );
                assert_eq!(seen.last(), Some(&(count, count)));
            }
        }
    }

    fn item(id: &str) -> String {
        format!(
            r#"{{"snippet":{{"title":"t"}},"contentDetails":{{"videoId":"{id}","videoPublishedAt":"2026-01-01T00:00:00Z"}}}}"#
        )
    }

    fn page(id: &str, next: Option<&str>) -> (u16, String) {
        let next = next.map_or_else(String::new, |t| format!(r#","nextPageToken":"{t}""#));
        (200, format!(r#"{{"items":[{}]{next}}}"#, item(id)))
    }

    /// Details for every requested ID except `gone`.
    fn details_of(url: &str, gone: &str) -> (u16, String) {
        let (_, ids) = url.split_once("&id=").unwrap();
        let items: Vec<_> = ids
            .split(',')
            .filter(|id| *id != gone)
            .map(|id| {
                serde_json::json!({"id": id,
                    "snippet": {"channelId": ID, "title": "d", "publishedAt": "2026-01-01T00:00:00Z"},
                    "contentDetails": {"duration": "PT1M"},
                    "statistics": {"viewCount": "9"}})
            })
            .collect();
        (200, serde_json::json!({ "items": items }).to_string())
    }

    #[test]
    fn a_favourite_channel_without_a_list_still_refreshes() {
        let (store, _) = setup(1);
        let list = store.library().unwrap()[0].lists[0].id;
        store.set_favorite_channel(ID, true, NOW).unwrap();
        store.remove_channel(list, ID).unwrap();
        let http = FakeHttp::new(|url| match source(url).strip_suffix(SUFFIX) {
            _ if url.contains("/videos?") => details_of(url, ""),
            Some("UULF") if url.contains("googleapis") => page("aaaaaaaaaaa", None),
            Some("UULF") => one("vvvvvvvvvvv"),
            _ => missing(),
        });
        let channels = store.channels_in(&Scope::All).unwrap();
        let report = run(&http, &store, &channels, Some("k"));
        assert!(
            report.failures.is_empty() && report.api_error.is_none(),
            "{report:?}"
        );
        assert_eq!(report.new_videos, 2);
        assert_eq!(
            store.channel_sync(ID).unwrap(),
            ChannelSync {
                popular_at: Some(NOW),
                history_at: Some(NOW),
            }
        );
        let refreshed = videos(&store);
        assert_eq!(refreshed.len(), 2);
        assert!(refreshed.iter().all(|video| video.duration == Some(60)));
        assert_eq!(requested(&http, "/videos?"), 1);

        store.set_favorite_video("aaaaaaaaaaa", true, NOW).unwrap();
        store.set_favorite_channel(ID, false, NOW).unwrap();
        let channels = store.channels_in(&Scope::All).unwrap();
        assert!(channels.is_empty());
        assert_eq!(store.channel_sync(ID).unwrap(), ChannelSync::default());
        assert!(videos(&store).is_empty());
        let before = http.requests.lock().unwrap().len();
        run(&http, &store, &channels, Some("k"));
        assert_eq!(http.requests.lock().unwrap().len(), before);
    }

    #[test]
    fn history_and_details() {
        let (store, channels) = setup(1);
        let http = FakeHttp::new(|url| {
            if url.contains("/videos?") {
                return details_of(url, "ggggggggggg");
            }
            if !url.contains("googleapis") {
                return missing_or_empty(url);
            }
            match source(url).strip_suffix(SUFFIX) {
                Some("UULF") if url.ends_with("pageToken=two") => page("bbbbbbbbbbb", None),
                Some("UULF") => page("aaaaaaaaaaa", Some("two")),
                Some("UUSH") => page("sssssssssss", None),
                Some("UULV") => page("ggggggggggg", None),
                _ => (500, String::new()),
            }
        });
        let report = run(&http, &store, &channels, Some("k"));
        assert!(
            report.failures.is_empty() && report.api_error.is_none(),
            "{report:?}"
        );
        assert_eq!(report.new_videos, 4);
        assert_eq!(store.channel_sync(ID).unwrap().history_at, Some(NOW));
        let videos = videos(&store);
        assert_eq!(
            videos.len(),
            3,
            "the video YouTube no longer returns is gone"
        );
        assert!(
            videos
                .iter()
                .all(|v| v.duration == Some(60) && v.views == Some(9))
        );
        assert_eq!(videos[2].kind, VideoKind::Short);
        assert!(store.videos_needing_details(NOW, 10).unwrap().is_empty());

        // Read once: nothing left to ask the API.
        let before = requested(&http, "googleapis");
        run(&http, &store, &channels, Some("k"));
        assert_eq!(requested(&http, "googleapis"), before);
    }

    fn missing_or_empty(url: &str) -> (u16, String) {
        if url.contains("channel_id=") {
            (200, feed(&[]))
        } else {
            missing()
        }
    }

    #[test]
    fn history_uses_all_uploads_when_there_is_no_videos_playlist() {
        let (store, channels) = setup(1);
        let http = FakeHttp::new(|url| {
            if url.contains("/videos?") {
                return details_of(url, "");
            }
            if !url.contains("googleapis") {
                return missing_or_empty(url);
            }
            match source(url).strip_suffix(SUFFIX) {
                Some("UUSH") => page("sssssssssss", None),
                Some("UU") => (
                    200,
                    format!(
                        r#"{{"items":[{},{}]}}"#,
                        item("sssssssssss"),
                        item("uuuuuuuuuuu")
                    ),
                ),
                _ => (404, error_body("playlistNotFound", "")),
            }
        });
        assert!(run(&http, &store, &channels, Some("k")).failures.is_empty());
        assert_eq!(
            kinds(&store),
            [
                ("sssssssssss".to_owned(), VideoKind::Short),
                ("uuuuuuuuuuu".to_owned(), VideoKind::Video),
            ]
        );
        assert_eq!(store.channel_sync(ID).unwrap().history_at, Some(NOW));
    }

    #[test]
    fn partial_history_is_not_marked_as_read() {
        // A repeated token, and a page that fails halfway.
        for broken in [page("bbbbbbbbbbb", Some("two")), (500, String::new())] {
            let (store, channels) = setup(1);
            let http = FakeHttp::new(move |url| {
                if url.contains("/videos?") {
                    details_of(url, "")
                } else if !url.contains("googleapis") {
                    missing_or_empty(url)
                } else if url.contains("pageToken=") {
                    broken.clone()
                } else {
                    page("aaaaaaaaaaa", Some("two"))
                }
            });
            let report = run(&http, &store, &channels, Some("k"));
            assert_eq!(report.failures.len(), 1);
            assert_eq!(store.channel_sync(ID).unwrap().history_at, None);
            assert!(!videos(&store).is_empty());
        }
    }

    #[test]
    fn a_key_problem_stops_all_api_work() {
        for (reason, quota) in [("quotaExceeded", true), ("keyInvalid", false)] {
            let (store, channels) = setup(3);
            let http = FakeHttp::new(move |url| {
                if url.contains("googleapis") {
                    (403, error_body(reason, ""))
                } else {
                    one("vvvvvvvvvvv")
                }
            });
            let report = run(&http, &store, &channels, Some("k"));
            assert_eq!(requested(&http, "googleapis"), 1);
            assert!(report.failures.is_empty());
            match report.api_error {
                Some(Error::Quota) => assert!(quota),
                Some(Error::InvalidKey) => assert!(!quota),
                other => panic!("{other:?}"),
            }
            assert_eq!(videos(&store).len(), 1, "RSS still ran");
        }
    }

    #[test]
    fn details_stop_at_a_hundred_calls() {
        let (store, channels) = setup(1);
        let many: Vec<_> = (0..5_100)
            .map(|i| VideoInfo {
                id: format!("video{i:06}"),
                title: "t".into(),
                published_at: 0,
                kind: None,
                views: None,
                duration: None,
            })
            .collect();
        store.upsert_videos(ID, &many, Origin::Rss, NOW).unwrap();
        store
            .set_channel_sync(
                ID,
                ChannelSync {
                    popular_at: Some(NOW),
                    history_at: Some(NOW),
                },
            )
            .unwrap();
        let http = FakeHttp::new(|url| {
            if url.contains("/videos?") {
                details_of(url, "")
            } else {
                missing_or_empty(url)
            }
        });
        run(&http, &store, &channels, Some("k"));
        assert_eq!(requested(&http, "/videos?"), 100);
    }

    #[test]
    fn stale_api_data_is_purged_even_without_a_key() {
        let (store, channels) = setup(1);
        let old = VideoInfo {
            id: "ooooooooooo".into(),
            title: "t".into(),
            published_at: 0,
            kind: None,
            views: None,
            duration: None,
        };
        store
            .upsert_videos(ID, &[old], Origin::Api, NOW - 31 * DAY)
            .unwrap();
        run(&FakeHttp::new(|_| missing()), &store, &channels, None);
        assert!(videos(&store).is_empty());
    }

    #[test]
    fn purged_history_is_read_again_when_a_key_returns() {
        let (store, channels) = setup(1);
        let http = FakeHttp::new(|url| match source(url).strip_suffix(SUFFIX) {
            _ if url.contains("/videos?") => details_of(url, ""),
            Some("UULF") if url.contains("googleapis") => page("aaaaaaaaaaa", None),
            _ => missing_or_empty(url),
        });
        run(&http, &store, &channels, Some("k"));
        assert_eq!(videos(&store).len(), 1);

        store.purge_stale_api_data(NOW + 31 * DAY).unwrap();
        assert!(videos(&store).is_empty());
        assert_eq!(store.channel_sync(ID).unwrap().history_at, None);
        run(&http, &store, &channels, Some("k"));
        assert_eq!(videos(&store).len(), 1);
    }

    #[test]
    fn a_marked_video_missing_from_youtube_is_not_requested_every_time() {
        let (store, channels) = setup(1);
        let marked = VideoInfo {
            id: "mmmmmmmmmmm".into(),
            title: "t".into(),
            published_at: 0,
            kind: None,
            views: None,
            duration: Some(60),
        };
        store
            .upsert_videos(ID, &[marked], Origin::Rss, NOW)
            .unwrap();
        store.set_later("mmmmmmmmmmm", true, NOW).unwrap();
        let http = FakeHttp::new(|url| {
            if url.contains("/videos?") {
                details_of(url, "mmmmmmmmmmm")
            } else {
                missing_or_empty(url)
            }
        });
        run(&http, &store, &channels, Some("k"));
        run(&http, &store, &channels, Some("k"));
        assert_eq!(requested(&http, "/videos?"), 1);
        let kept = videos(&store);
        assert_eq!(kept.len(), 1, "the user's mark keeps it");
        assert_eq!(kept[0].duration, None, "nothing would refresh it");
    }
}
