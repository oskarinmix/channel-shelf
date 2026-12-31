//! YouTube Data API v3. The key only ever travels in a header.

use super::{ChannelRef, input, page::decode_entities};
use crate::{
    ChannelInfo, Error, Result, VideoInfo, http::Http, is_channel_id, is_video_id, trusted_avatar,
};
use serde_json::Value;

fn get(http: &dyn Http, path: &str, key: &str) -> Result<Value> {
    let url = format!("https://www.googleapis.com/youtube/v3/{path}");
    let response = http.get(&url, &[("X-Goog-Api-Key", key.trim())])?;
    let body = serde_json::from_slice::<Value>(&response.body);
    match response.status {
        200..=299 => body.map_err(|error| Error::Format(format!("API: {error}"))),
        status => Err(failure(status, &body.unwrap_or_default())),
    }
}

fn failure(status: u16, body: &Value) -> Error {
    let error = &body["error"];
    let reason = error["errors"][0]["reason"].as_str().unwrap_or_default();
    let message = error["message"].as_str().unwrap_or_default();
    match reason {
        "quotaExceeded" | "dailyLimitExceeded" | "rateLimitExceeded" => Error::Quota,
        "playlistNotFound" => Error::NotFound,
        "keyInvalid" | "keyExpired" | "accessNotConfigured" | "forbidden" | "ipRefererBlocked" => {
            Error::InvalidKey
        }
        _ if status == 404 => Error::NotFound,
        _ if status == 401 => Error::InvalidKey,
        _ if matches!(status, 400 | 403) && message.contains("API key") => Error::InvalidKey,
        _ => Error::Http(status),
    }
}

fn items(body: &Value) -> &[Value] {
    body["items"].as_array().map_or(&[], Vec::as_slice)
}

fn avatar(snippet: &Value) -> Option<String> {
    ["medium", "default", "high"]
        .iter()
        .find_map(|size| snippet["thumbnails"][size]["url"].as_str())
        .and_then(trusted_avatar)
}

fn channel_info(id: &str, snippet: &Value) -> Option<ChannelInfo> {
    Some(ChannelInfo {
        id: is_channel_id(id).then(|| id.to_owned())?,
        title: snippet["title"].as_str()?.to_owned(),
        // Older custom addresses without `@` are not handles.
        handle: snippet["customUrl"]
            .as_str()
            .and_then(|url| url.strip_prefix('@'))
            .map(str::to_owned),
        avatar_url: avatar(snippet),
    })
}

/// `None` when the API cannot look this reference up (`/c/name`).
pub(super) fn resolve(
    http: &dyn Http,
    reference: &ChannelRef,
    key: &str,
) -> Result<Option<ChannelInfo>> {
    let filter = match reference {
        ChannelRef::Id(id) => format!("id={}", input::percent_encode(id)),
        ChannelRef::Handle(handle) => {
            format!("forHandle=%40{}", input::percent_encode(handle))
        }
        ChannelRef::Legacy(path) => match path.strip_prefix("user/") {
            // The name is still encoded as it was in the link.
            Some(name) => format!("forUsername={name}"),
            None => return Ok(None),
        },
        ChannelRef::Video(id) => {
            let body = get(
                http,
                &format!("videos?part=snippet&id={}", input::percent_encode(id)),
                key,
            )?;
            let video = items(&body).first().ok_or(Error::NotFound)?;
            let channel = video["snippet"]["channelId"]
                .as_str()
                .filter(|channel| is_channel_id(channel))
                .ok_or_else(|| Error::Format("video without a channel".into()))?;
            format!("id={channel}")
        }
    };
    let body = get(http, &format!("channels?part=snippet&{filter}"), key)?;
    let item = items(&body).first().ok_or(Error::NotFound)?;
    item["id"]
        .as_str()
        .and_then(|id| channel_info(id, &item["snippet"]))
        .map(Some)
        .ok_or_else(|| Error::Format("incomplete channel".into()))
}

pub(super) fn search(http: &dyn Http, query: &str, key: &str) -> Result<Vec<ChannelInfo>> {
    let body = get(
        http,
        &format!(
            "search?part=snippet&type=channel&maxResults=10&q={}",
            input::percent_encode(query)
        ),
        key,
    )?;
    Ok(items(&body)
        .iter()
        .filter_map(|item| {
            let mut info = channel_info(item["id"]["channelId"].as_str()?, &item["snippet"])?;
            // Search results, unlike other answers, are HTML-escaped.
            info.title = decode_entities(&info.title);
            Some(info)
        })
        .collect())
}

pub(super) fn check(http: &dyn Http, key: &str) -> Result<()> {
    get(http, "i18nLanguages?part=snippet", key).map(drop)
}

pub(crate) struct Page {
    pub videos: Vec<VideoInfo>,
    pub next: Option<String>,
}

/// One page of an upload playlist. `Error::NotFound` when it does not exist.
pub(crate) fn playlist_page(
    http: &dyn Http,
    playlist: &str,
    token: Option<&str>,
    key: &str,
) -> Result<Page> {
    let mut path = format!(
        "playlistItems?part=snippet,contentDetails&maxResults=50&playlistId={}",
        input::percent_encode(playlist)
    );
    if let Some(token) = token {
        path.push_str(&format!("&pageToken={}", input::percent_encode(token)));
    }
    let body = get(http, &path, key)?;
    if !body["items"].is_array() {
        return Err(Error::Format("playlist without items".into()));
    }
    Ok(Page {
        // Private and deleted videos have no publication date.
        videos: items(&body)
            .iter()
            .filter_map(|item| {
                let details = &item["contentDetails"];
                Some(VideoInfo {
                    id: details["videoId"]
                        .as_str()
                        .filter(|id| is_video_id(id))?
                        .to_owned(),
                    title: item["snippet"]["title"].as_str()?.to_owned(),
                    published_at: timestamp(&details["videoPublishedAt"])?,
                    kind: None,
                    views: None,
                    duration: None,
                })
            })
            .collect(),
        next: body["nextPageToken"].as_str().map(str::to_owned),
    })
}

fn timestamp(value: &Value) -> Option<i64> {
    Some(value.as_str()?.parse::<jiff::Timestamp>().ok()?.as_second())
}

/// Details of up to 50 videos, each with its channel ID. Videos that YouTube no
/// longer returns are absent.
pub(crate) fn details(
    http: &dyn Http,
    ids: &[String],
    key: &str,
) -> Result<Vec<(String, VideoInfo)>> {
    let body = get(
        http,
        &format!(
            "videos?part=snippet,contentDetails,statistics&maxResults=50&id={}",
            ids.join(",")
        ),
        key,
    )?;
    // Missing videos get deleted, so an odd answer must not look like an empty one.
    if !body["items"].is_array() {
        return Err(Error::Format("video list without items".into()));
    }
    items(&body)
        .iter()
        .map(|item| video(item).ok_or_else(|| Error::Format("incomplete video details".into())))
        .collect()
}

fn video(item: &Value) -> Option<(String, VideoInfo)> {
    let snippet = &item["snippet"];
    let info = VideoInfo {
        id: item["id"].as_str().filter(|id| is_video_id(id))?.to_owned(),
        title: snippet["title"].as_str()?.to_owned(),
        published_at: timestamp(&snippet["publishedAt"])?,
        // Left to the typed playlists: here a premiere looks the same as a stream.
        kind: None,
        views: item["statistics"]["viewCount"]
            .as_str()
            .and_then(|views| views.parse().ok()),
        duration: item["contentDetails"]["duration"]
            .as_str()
            .and_then(duration),
    };
    Some((snippet["channelId"].as_str()?.to_owned(), info))
}

/// Seconds in an ISO 8601 duration such as `P1DT2H3M4S`. Zero, which upcoming
/// streams report, counts as unknown.
fn duration(text: &str) -> Option<u32> {
    let mut rest = text.strip_prefix('P')?;
    let mut total = 0u32;
    let mut in_time = false;
    while !rest.is_empty() {
        if let Some(time) = rest.strip_prefix('T') {
            in_time = true;
            rest = time;
        }
        let digits = rest.find(|c: char| !c.is_ascii_digit())?;
        let number: u32 = rest[..digits].parse().ok()?;
        let unit = match (in_time, rest[digits..].chars().next()?) {
            (false, 'W') => 604_800,
            (false, 'D') => 86_400,
            (true, 'H') => 3_600,
            (true, 'M') => 60,
            (true, 'S') => 1,
            _ => return None,
        };
        total = total.checked_add(number.checked_mul(unit)?)?;
        rest = &rest[digits + 1..];
    }
    (total > 0).then_some(total)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::http::{Response, fake::FakeHttp};
    use std::sync::Mutex;

    const ID: &str = "UCsBjURrPoezykLs9EqgamOA";

    pub(crate) fn error_body(reason: &str, message: &str) -> String {
        serde_json::json!({"error": {"message": message, "errors": [{"reason": reason}]}})
            .to_string()
    }

    fn channel_body() -> String {
        serde_json::json!({"items": [{"id": ID, "snippet": {
            "title": "Fireship",
            "customUrl": "@fireship",
            "thumbnails": {"medium": {"url": "https://yt3.ggpht.com/a"}},
        }}]})
        .to_string()
    }

    fn fireship() -> ChannelInfo {
        ChannelInfo {
            id: ID.into(),
            title: "Fireship".into(),
            handle: Some("fireship".into()),
            avatar_url: Some("https://yt3.ggpht.com/a".into()),
        }
    }

    #[test]
    fn channel_filters() {
        for (reference, filter) in [
            (ChannelRef::Id(ID.into()), format!("id={ID}")),
            (ChannelRef::Handle("ñ".into()), "forHandle=%40%C3%B1".into()),
            (
                ChannelRef::Legacy("user/old".into()),
                "forUsername=old".into(),
            ),
        ] {
            let http = FakeHttp::new(|_| (200, channel_body()));
            assert_eq!(resolve(&http, &reference, "k").unwrap(), Some(fireship()));
            assert_eq!(
                *http.requests.lock().unwrap(),
                [format!(
                    "https://www.googleapis.com/youtube/v3/channels?part=snippet&{filter}"
                )]
            );
        }
    }

    #[test]
    fn custom_paths_cannot_be_looked_up() {
        let http = FakeHttp::new(|_| (500, String::new()));
        let custom = ChannelRef::Legacy("c/x".into());
        assert_eq!(resolve(&http, &custom, "k").unwrap(), None);
        assert!(http.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn video_resolves_to_its_channel() {
        let http = FakeHttp::new(|url| {
            if url.contains("/videos?") {
                (
                    200,
                    format!(r#"{{"items":[{{"snippet":{{"channelId":"{ID}"}}}}]}}"#),
                )
            } else {
                (200, channel_body())
            }
        });
        let video = ChannelRef::Video("dQw4w9WgXcQ".into());
        assert_eq!(resolve(&http, &video, "k").unwrap(), Some(fireship()));
    }

    #[test]
    fn nothing_found() {
        let http = FakeHttp::new(|_| (200, "{}".into()));
        let reference = ChannelRef::Handle("who".into());
        assert!(matches!(
            resolve(&http, &reference, "k"),
            Err(Error::NotFound)
        ));
    }

    #[test]
    fn key_goes_in_the_header_only() {
        struct Spy(Mutex<Vec<String>>);
        impl Http for Spy {
            fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response> {
                assert!(!url.contains("sekret"));
                assert_eq!(headers, [("X-Goog-Api-Key", "sekret")]);
                self.0.lock().unwrap().push(url.into());
                Ok(Response {
                    status: 200,
                    body: br#"{"items":[]}"#.to_vec(),
                })
            }
        }
        let spy = Spy(Mutex::default());
        check(&spy, " sekret\n").unwrap();
        search(&spy, "a b", "sekret").unwrap();
        assert!(spy.0.lock().unwrap()[1].ends_with("maxResults=10&q=a%20b"));
    }

    #[test]
    fn search_results() {
        let http = FakeHttp::new(|_| {
            let body = serde_json::json!({"items": [
                {"id": {"channelId": ID}, "snippet": {
                    "title": "Tom &amp; Jerry",
                    "thumbnails": {"default": {"url": "https://evil.example/a"}},
                }},
                {"id": {"channelId": "bad"}, "snippet": {"title": "x"}},
            ]});
            (200, body.to_string())
        });
        assert_eq!(
            search(&http, "tom", "k").unwrap(),
            [ChannelInfo {
                id: ID.into(),
                title: "Tom & Jerry".into(),
                handle: None,
                avatar_url: None,
            }]
        );
    }

    #[test]
    fn errors_are_classified() {
        let check_with = |status, body: String| {
            let http = FakeHttp::new(move |_| (status, body.clone()));
            check(&http, "k").unwrap_err()
        };
        for reason in ["quotaExceeded", "dailyLimitExceeded", "rateLimitExceeded"] {
            let error = check_with(403, error_body(reason, ""));
            assert!(matches!(error, Error::Quota), "{reason}");
        }
        for (status, reason, message) in [
            (400, "keyInvalid", ""),
            (
                400,
                "badRequest",
                "API key not valid. Please pass a valid API key.",
            ),
            (403, "accessNotConfigured", ""),
            (403, "forbidden", ""),
            (401, "authError", ""),
        ] {
            let error = check_with(status, error_body(reason, message));
            assert!(matches!(error, Error::InvalidKey), "{reason}");
        }
        assert!(matches!(
            check_with(404, error_body("playlistNotFound", "")),
            Error::NotFound
        ));
        assert!(matches!(check_with(404, String::new()), Error::NotFound));
        assert!(matches!(
            check_with(400, error_body("badRequest", "Bad filter")),
            Error::Http(400)
        ));
        assert!(matches!(check_with(503, "<html>".into()), Error::Http(503)));
        assert!(matches!(check_with(200, "<html>".into()), Error::Format(_)));
    }

    #[test]
    fn durations() {
        assert_eq!(duration("PT1H2M3S"), Some(3723));
        assert_eq!(duration("P1DT2H"), Some(93_600));
        assert_eq!(duration("P1W"), Some(604_800));
        assert_eq!(duration("PT45S"), Some(45));
        for text in [
            "P0D",
            "PT0S",
            "",
            "P",
            "1H",
            "PT1X",
            "P1H",
            "PT",
            "PT99999999H",
        ] {
            assert_eq!(duration(text), None, "{text}");
        }
    }

    #[test]
    fn video_details() {
        let http = FakeHttp::new(|_| {
            let body = serde_json::json!({"items": [
                {"id": "aaaaaaaaaaa",
                 "snippet": {"channelId": ID, "title": "A", "publishedAt": "1970-01-01T00:01:00Z"},
                 "contentDetails": {"duration": "PT2M"},
                 "statistics": {"viewCount": "7"}},
                {"id": "bbbbbbbbbbb",
                 "snippet": {"channelId": ID, "title": "B", "publishedAt": "1970-01-01T00:02:00Z"},
                 "contentDetails": {"duration": "P0D"},
                 "statistics": {},
                 "liveStreamingDetails": {}},
            ]});
            (200, body.to_string())
        });
        let videos = details(&http, &["aaaaaaaaaaa".into(), "bbbbbbbbbbb".into()], "k").unwrap();
        let info = |id: &str, title: &str, published_at, kind, views, duration| {
            (
                ID.to_owned(),
                VideoInfo {
                    id: id.into(),
                    title: title.into(),
                    published_at,
                    kind,
                    views,
                    duration,
                },
            )
        };
        assert_eq!(
            videos,
            [
                info("aaaaaaaaaaa", "A", 60, None, Some(7), Some(120)),
                info("bbbbbbbbbbb", "B", 120, None, None, None),
            ]
        );
        assert!(
            http.requests.lock().unwrap()[0].contains("part=snippet,contentDetails,statistics&")
        );
    }

    #[test]
    fn an_answer_without_items_is_not_an_empty_one() {
        let http = FakeHttp::new(|_| (200, "{}".into()));
        assert!(matches!(details(&http, &[], "k"), Err(Error::Format(_))));
        assert!(matches!(
            playlist_page(&http, "UU", None, "k"),
            Err(Error::Format(_))
        ));
    }

    #[test]
    fn playlist_pages() {
        let http = FakeHttp::new(|_| {
            let body = serde_json::json!({"nextPageToken": "T2", "items": [
                {"snippet": {"title": "A"}, "contentDetails": {
                    "videoId": "aaaaaaaaaaa", "videoPublishedAt": "1970-01-01T00:01:00Z"}},
                {"snippet": {"title": "Private video"}, "contentDetails": {
                    "videoId": "bbbbbbbbbbb"}},
            ]});
            (200, body.to_string())
        });
        let page = playlist_page(&http, "UUxyz", Some("T1"), "k").unwrap();
        assert_eq!(page.next.as_deref(), Some("T2"));
        assert_eq!(page.videos.len(), 1);
        assert!(http.requests.lock().unwrap()[0].ends_with("playlistId=UUxyz&pageToken=T1"));
    }
}
