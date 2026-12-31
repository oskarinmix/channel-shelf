//! Resolving a channel without an API key: channel pages, oEmbed and the feed.

use super::{ChannelRef, input, rss};
use crate::{ChannelInfo, Error, Result, http::Http, is_channel_id, trusted_avatar};

/// Declines optional cookies, so the EU consent page does not replace the channel page.
const HEADERS: &[(&str, &str)] = &[("Cookie", "SOCS=CAI")];

pub(super) fn resolve(http: &dyn Http, reference: &ChannelRef) -> Result<ChannelInfo> {
    match reference {
        ChannelRef::Id(id) => from_feed(http, id),
        ChannelRef::Handle(handle) => from_page(
            http,
            &format!("@{}", input::percent_encode(handle)),
            Some(handle),
        ),
        ChannelRef::Legacy(path) => from_page(http, path, None),
        ChannelRef::Video(id) => {
            let author = video_author(http, id)?;
            match input::parse(&author) {
                Some(ChannelRef::Video(_)) | None => {
                    Err(Error::Format("unknown author address".into()))
                }
                Some(channel) => resolve(http, &channel),
            }
        }
    }
}

fn from_feed(http: &dyn Http, id: &str) -> Result<ChannelInfo> {
    if !is_channel_id(id) {
        return Err(Error::BadInput(id.to_owned()));
    }
    let response = http.get(&rss::url("channel_id", id), &[])?.ok()?;
    let title = rss::parse(&response.text())?
        .title
        .ok_or_else(|| Error::Format("feed without a title".into()))?;
    Ok(ChannelInfo {
        id: id.to_owned(),
        title,
        handle: None,
        avatar_url: None,
    })
}

fn video_author(http: &dyn Http, id: &str) -> Result<String> {
    let video = format!("https://www.youtube.com/watch?v={id}");
    let url = format!(
        "https://www.youtube.com/oembed?format=json&url={}",
        input::percent_encode(&video)
    );
    let response = http.get(&url, HEADERS)?;
    // oEmbed answers 400, not 404, for a video that does not exist.
    if response.status == 400 {
        return Err(Error::NotFound);
    }
    // It also refuses public videos that cannot be embedded.
    if matches!(response.status, 401 | 403) {
        return watch_page_author(http, &video);
    }
    serde_json::from_slice::<serde_json::Value>(&response.ok()?.body)
        .ok()
        .and_then(|json| Some(json.get("author_url")?.as_str()?.to_owned()))
        .ok_or_else(|| Error::Format("oEmbed answer without an author".into()))
}

fn watch_page_author(http: &dyn Http, video: &str) -> Result<String> {
    let html = http.get(video, HEADERS)?.ok()?;
    let html = html.text();
    let id = html
        .split_once("\"externalChannelId\":\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(id, _)| id)
        .filter(|id| is_channel_id(id))
        // Private and deleted videos have no channel on their page.
        .ok_or(Error::NotFound)?;
    Ok(format!("https://www.youtube.com/channel/{id}"))
}

fn from_page(http: &dyn Http, path: &str, handle: Option<&str>) -> Result<ChannelInfo> {
    let url = format!("https://www.youtube.com/{path}");
    let response = http.get(&url, HEADERS)?.ok()?;
    let html = response.text();

    let id = tags(&html, "link")
        .find(|tag| attribute(tag, "rel") == Some("canonical"))
        .and_then(|tag| attribute(&tag, "href"))
        .and_then(|href| href.split_once("youtube.com/channel/"))
        .map(|(_, id)| id)
        .filter(|id| is_channel_id(id))
        .ok_or_else(|| Error::Format("page without a channel id".into()))?;
    let property = |name: &str| {
        tags(&html, "meta")
            .find(|tag| attribute(tag, "property") == Some(name))
            .and_then(|tag| attribute(&tag, "content"))
            .map(decode_entities)
    };
    let title = property("og:title")
        .filter(|title| !title.is_empty())
        .ok_or_else(|| Error::Format("page without a title".into()))?;

    Ok(ChannelInfo {
        id: id.to_owned(),
        title,
        handle: page_handle(&html).or_else(|| handle.map(str::to_owned)),
        avatar_url: property("og:image").and_then(|url| trusted_avatar(&url)),
    })
}

/// `vanityChannelUrl` is about the page's own channel; other handle links on the
/// page may belong to featured channels.
fn page_handle(html: &str) -> Option<String> {
    let (_, rest) = html.split_once("\"vanityChannelUrl\":\"")?;
    let (address, _) = rest.split_once('"')?;
    match input::parse(address)? {
        ChannelRef::Handle(handle) => Some(handle),
        _ => None,
    }
}

/// The attribute text of every `<name ...>` tag.
fn tags<'a>(html: &'a str, name: &'static str) -> impl Iterator<Item = Vec<(&'a str, &'a str)>> {
    html.split('<').filter_map(move |chunk| {
        let rest = chunk.strip_prefix(name)?;
        rest.starts_with(|c: char| c.is_ascii_whitespace())
            .then(|| attributes(rest))
    })
}

fn attributes(mut rest: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        let end = rest
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(rest.len());
        if end == 0 {
            return found;
        }
        let (name, tail) = rest.split_at(end);
        let Some(value) = tail.trim_start().strip_prefix('=') else {
            rest = tail;
            continue;
        };
        let value = value.trim_start();
        let quoted = value
            .strip_prefix('"')
            .and_then(|v| v.split_once('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.split_once('\'')));
        let (value, tail) = quoted.unwrap_or_else(|| {
            let end = value
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .unwrap_or(value.len());
            value.split_at(end)
        });
        found.push((name, value));
        rest = tail;
    }
}

fn attribute<'a>(tag: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
    tag.iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| *value)
}

pub(super) fn decode_entities(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        let entity = rest
            .find(';')
            .filter(|end| *end <= 10)
            .and_then(|end| Some((entity(&rest[1..end])?, end)));
        match entity {
            Some((character, end)) => {
                decoded.push(character);
                rest = &rest[end + 1..];
            }
            None => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{Response, fake::FakeHttp};
    use std::sync::Mutex;

    const ID: &str = "UCsBjURrPoezykLs9EqgamOA";
    const AVATAR: &str = "https://yt3.googleusercontent.com/abc=s900";

    fn page(avatar: &str) -> String {
        format!(
            "<html><head><meta name=\"x\" content=\"a>b\">\
             <link rel=\"canonical\" href=\"https://www.youtube.com/channel/{ID}\">\
             <meta property=\"og:title\" content=\"Let&#39;s &amp; &quot;Go&quot; &#x41; & more\">\
             <meta property=\"og:image\" content=\"{avatar}\"></head><body><script>\
             {{\"vanityChannelUrl\":\"http://www.youtube.com/@LetsGo\"}}</script></body></html>"
        )
    }

    fn expected() -> ChannelInfo {
        ChannelInfo {
            id: ID.into(),
            title: "Let's & \"Go\" A & more".into(),
            handle: Some("LetsGo".into()),
            avatar_url: Some(AVATAR.into()),
        }
    }

    #[test]
    fn handle_and_legacy_read_the_page_once() {
        for (reference, url) in [
            (
                ChannelRef::Handle("letsgo".into()),
                "https://www.youtube.com/@letsgo",
            ),
            (
                ChannelRef::Handle("ñu".into()),
                "https://www.youtube.com/@%C3%B1u",
            ),
            (
                ChannelRef::Legacy("user/old".into()),
                "https://www.youtube.com/user/old",
            ),
        ] {
            let http = FakeHttp::new(|_| (200, page(AVATAR)));
            assert_eq!(resolve(&http, &reference).unwrap(), expected());
            assert_eq!(*http.requests.lock().unwrap(), [url]);
        }
    }

    #[test]
    fn sends_the_consent_cookie() {
        struct Spy(Mutex<Vec<(String, String)>>);
        impl Http for Spy {
            fn get(&self, _: &str, headers: &[(&str, &str)]) -> Result<Response> {
                let mut seen = self.0.lock().unwrap();
                seen.extend(headers.iter().map(|(a, b)| (a.to_string(), b.to_string())));
                Ok(Response {
                    status: 200,
                    body: page(AVATAR).into_bytes(),
                })
            }
        }
        let spy = Spy(Mutex::default());
        resolve(&spy, &ChannelRef::Handle("letsgo".into())).unwrap();
        assert_eq!(
            *spy.0.lock().unwrap(),
            [("Cookie".to_owned(), "SOCS=CAI".to_owned())]
        );
    }

    #[test]
    fn untrusted_avatar_and_missing_handle() {
        let html = page("https://evil.example/a.png").replace("vanityChannelUrl", "other");
        let http = FakeHttp::new(|_| (200, html.clone()));
        let info = resolve(&http, &ChannelRef::Legacy("c/x".into())).unwrap();
        assert_eq!((info.handle, info.avatar_url), (None, None));
        let info = resolve(&http, &ChannelRef::Handle("typed".into())).unwrap();
        assert_eq!(info.handle.as_deref(), Some("typed"));
    }

    #[test]
    fn page_failures() {
        let get = |status, body: &str| {
            let body = body.to_owned();
            let http = FakeHttp::new(move |_| (status, body.clone()));
            resolve(&http, &ChannelRef::Handle("who".into()))
        };
        assert!(matches!(get(404, ""), Err(Error::NotFound)));
        assert!(matches!(get(500, ""), Err(Error::Http(500))));
        assert!(matches!(get(200, "<html>"), Err(Error::Format(_))));
        let wrong = "<link rel=\"canonical\" href=\"https://www.youtube.com/channel/nope\">";
        assert!(matches!(get(200, wrong), Err(Error::Format(_))));
    }

    #[test]
    fn video_goes_through_oembed() {
        let http = FakeHttp::new(|url| {
            if url.contains("/oembed") {
                (
                    200,
                    r#"{"author_url":"https://www.youtube.com/@letsgo"}"#.into(),
                )
            } else {
                (200, page(AVATAR))
            }
        });
        let video = ChannelRef::Video("dQw4w9WgXcQ".into());
        assert_eq!(resolve(&http, &video).unwrap(), expected());
        assert_eq!(
            *http.requests.lock().unwrap(),
            [
                "https://www.youtube.com/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ",
                "https://www.youtube.com/@letsgo",
            ]
        );
    }

    #[test]
    fn a_video_that_cannot_be_embedded_is_read_from_its_page() {
        let answer = |page: String| {
            FakeHttp::new(move |url| {
                if url.contains("/oembed") {
                    (401, "Unauthorized".into())
                } else {
                    (200, page.clone())
                }
            })
        };
        let id = "UCsBjURrPoezykLs9EqgamOA";
        let found = answer(format!(r#"{{"externalChannelId":"{id}","other":1}}"#));
        assert_eq!(
            video_author(&found, "dQw4w9WgXcQ").unwrap(),
            format!("https://www.youtube.com/channel/{id}")
        );
        let private = answer("<html></html>".into());
        assert!(matches!(
            video_author(&private, "dQw4w9WgXcQ"),
            Err(Error::NotFound)
        ));
    }

    #[test]
    fn video_failures() {
        let get = |status, body: &str| {
            let body = body.to_owned();
            let http = FakeHttp::new(move |_| (status, body.clone()));
            resolve(&http, &ChannelRef::Video("dQw4w9WgXcQ".into()))
        };
        assert!(matches!(get(400, "Bad Request"), Err(Error::NotFound)));
        assert!(matches!(get(404, ""), Err(Error::NotFound)));
        assert!(matches!(get(401, ""), Err(Error::Http(401))));
        assert!(matches!(get(200, "{}"), Err(Error::Format(_))));
        let elsewhere = r#"{"author_url":"https://evil.example/@x"}"#;
        assert!(matches!(get(200, elsewhere), Err(Error::Format(_))));
    }

    #[test]
    fn id_takes_the_title_from_the_feed() {
        let http = FakeHttp::new(|_| (200, rss::tests::feed(&[])));
        let info = resolve(&http, &ChannelRef::Id(ID.into())).unwrap();
        assert_eq!(
            info,
            ChannelInfo {
                id: ID.into(),
                title: "The channel".into(),
                handle: None,
                avatar_url: None,
            }
        );
        assert_eq!(
            *http.requests.lock().unwrap(),
            [format!(
                "https://www.youtube.com/feeds/videos.xml?channel_id={ID}"
            )]
        );
        let http = FakeHttp::new(|_| (404, String::new()));
        assert!(matches!(
            resolve(&http, &ChannelRef::Id(ID.into())),
            Err(Error::NotFound)
        ));
    }
}
