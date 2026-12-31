//! Turning pasted text into channel references.

use super::ChannelRef;
use crate::{Error, Result, is_channel_id, is_video_id};
use std::collections::HashSet;
use unicode_normalization::char::is_combining_mark;
use url::Url;

const HOSTS: &[&str] = &[
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtu.be",
];

pub(super) fn parse_inputs(text: &str) -> Vec<Result<ChannelRef>> {
    let mut references = Vec::new();
    let mut bad = HashSet::new();
    let mut parsed = Vec::new();
    for piece in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        if piece.is_empty() {
            continue;
        }
        match parse(piece) {
            Some(reference) if !references.contains(&reference) => {
                references.push(reference.clone());
                parsed.push(Ok(reference));
            }
            None if bad.insert(piece) => parsed.push(Err(Error::BadInput(piece.to_owned()))),
            _ => {}
        }
    }
    parsed
}

/// One piece of pasted text.
pub(super) fn parse(piece: &str) -> Option<ChannelRef> {
    if let Some(name) = piece.strip_prefix('@') {
        return is_handle(name, 1).then(|| ChannelRef::Handle(name.to_owned()));
    }
    if is_channel_id(piece) {
        return Some(ChannelRef::Id(piece.to_owned()));
    }
    // A handle may contain dots, so only a slash or a known host makes a link.
    if piece.contains(['/', '?']) || HOSTS.iter().any(|h| piece.eq_ignore_ascii_case(h)) {
        return parse_link(piece);
    }
    is_handle(piece, 3).then(|| ChannelRef::Handle(piece.to_owned()))
}

/// Links are lenient about length: YouTube allows very short names in some scripts.
fn is_handle(name: &str, min: usize) -> bool {
    (min..=30).contains(&name.chars().count())
        && name.chars().all(|c| {
            c.is_alphanumeric() || is_combining_mark(c) || matches!(c, '.' | '_' | '-' | '·')
        })
}

fn parse_link(piece: &str) -> Option<ChannelRef> {
    let url = if piece.contains("://") {
        Url::parse(piece)
    } else {
        Url::parse(&format!("https://{piece}"))
    }
    .ok()?;
    let host = url.host_str()?;
    if !matches!(url.scheme(), "http" | "https") || !HOSTS.contains(&host) {
        return None;
    }
    let video = |id: &str| {
        // `/embed/videoseries` is a playlist player that happens to look like an ID.
        (is_video_id(id) && id != "videoseries").then(|| ChannelRef::Video(id.to_owned()))
    };
    let mut segments = url.path_segments()?;
    let first = segments.next()?;
    let second = segments.next().unwrap_or_default();
    if host == "youtu.be" {
        return video(first);
    }
    let decoded = percent_decode(first)?;
    if let Some(name) = decoded.strip_prefix('@') {
        return is_handle(name, 1).then(|| ChannelRef::Handle(name.to_owned()));
    }
    match first {
        "channel" => is_channel_id(second).then(|| ChannelRef::Id(second.to_owned())),
        "user" | "c" if !second.is_empty() => Some(ChannelRef::Legacy(format!("{first}/{second}"))),
        "watch" => video(&url.query_pairs().find(|(key, _)| key == "v")?.1),
        "shorts" | "live" | "embed" => video(second),
        _ => None,
    }
}

/// `None` when the result is not UTF-8.
pub(super) fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let escaped = match (first, tail) {
            (b'%', [high, low, ..]) => (*high as char)
                .to_digit(16)
                .zip((*low as char).to_digit(16)),
            _ => None,
        };
        match escaped {
            Some((high, low)) => {
                bytes.push((high * 16 + low) as u8);
                rest = &tail[2..];
            }
            None => {
                bytes.push(first);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).ok()
}

/// Encodes everything but the characters that are safe in a path or query value.
pub(super) fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChannelRef::{Handle, Id, Legacy, Video};

    const ID: &str = "UCsBjURrPoezykLs9EqgamOA";

    fn one(text: &str) -> Option<ChannelRef> {
        parse(text)
    }

    fn handle(name: &str) -> Option<ChannelRef> {
        Some(Handle(name.into()))
    }

    #[test]
    fn handles_and_ids() {
        assert_eq!(one("@Fireship"), handle("Fireship"));
        assert_eq!(one("mid.u_dev-1"), handle("mid.u_dev-1"));
        assert_eq!(one("programación"), handle("programación"));
        assert_eq!(one("チャンネル"), handle("チャンネル"));
        assert_eq!(one("@स्वास्थ्य"), handle("स्वास्थ्य"));
        assert_eq!(one("@บ้านสวน"), handle("บ้านสวน"));
        assert_eq!(one("@col·lecció"), handle("col·lecció"));
        assert_eq!(one(ID), Some(Id(ID.into())));
        assert_eq!(one("ab"), None);
        assert_eq!(one(&"a".repeat(31)), None);
        assert_eq!(one("@"), None);
        assert_eq!(one("hello!"), None);
    }

    #[test]
    fn links_on_every_host_with_or_without_scheme() {
        for prefix in [
            "https://www.youtube.com",
            "http://youtube.com",
            "m.youtube.com",
            "music.youtube.com",
            "www.youtube.com",
            "youtube.com",
        ] {
            let link = |path: &str| one(&format!("{prefix}{path}"));
            assert_eq!(link("/@Fireship"), handle("Fireship"));
            assert_eq!(link("/@Fireship/videos?x=1"), handle("Fireship"));
            assert_eq!(link(&format!("/channel/{ID}/about")), Some(Id(ID.into())));
            assert_eq!(link("/user/someone"), Some(Legacy("user/someone".into())));
            assert_eq!(link("/c/Name"), Some(Legacy("c/Name".into())));
            for path in [
                "/watch?v=dQw4w9WgXcQ&t=3",
                "/shorts/dQw4w9WgXcQ",
                "/live/dQw4w9WgXcQ?si=a",
                "/embed/dQw4w9WgXcQ",
            ] {
                assert_eq!(link(path), Some(Video("dQw4w9WgXcQ".into())), "{path}");
            }
        }
        for link in ["youtu.be/dQw4w9WgXcQ", "https://youtu.be/dQw4w9WgXcQ?si=a"] {
            assert_eq!(one(link), Some(Video("dQw4w9WgXcQ".into())));
        }
    }

    #[test]
    fn handles_in_links_are_percent_decoded() {
        let expected = handle("programación");
        assert_eq!(one("youtube.com/@programaci%C3%B3n"), expected);
        assert_eq!(one("youtube.com/@programación"), expected);
        assert_eq!(one("youtube.com/%40programaci%C3%B3n"), expected);
        assert_eq!(one("youtube.com/@%FF%FE"), None);
    }

    #[test]
    fn rejects_other_hosts_and_useless_links() {
        for text in [
            "https://vimeo.com/@Fireship",
            "youtube.com.evil.example/@Fireship",
            "https://youtube.com@evil.example/@Fireship",
            "ftp://youtube.com/@Fireship",
            "youtube.com",
            "youtube.com/",
            "youtube.com/feed/subscriptions",
            "youtube.com/channel/nope",
            "youtube.com/watch?v=short",
            "youtube.com/embed/videoseries?list=PL1",
            "youtu.be/",
        ] {
            assert_eq!(one(text), None, "{text}");
        }
    }

    #[test]
    fn splits_and_drops_duplicates() {
        let parsed = parse_inputs("@Fireship, youtube.com/@Fireship;\n a! a!\t midudev ");
        let parsed: Vec<_> = parsed
            .into_iter()
            .map(|item| item.map_err(|error| error.to_string()))
            .collect();
        assert_eq!(
            parsed,
            [
                Ok(Handle("Fireship".into())),
                Err(Error::BadInput("a!".into()).to_string()),
                Ok(Handle("midudev".into())),
            ]
        );
        assert!(parse_inputs(" , ;").is_empty());
    }

    #[test]
    fn encoding_round_trips() {
        assert_eq!(percent_encode("a b/ó"), "a%20b%2F%C3%B3");
        assert_eq!(percent_decode("a%20b%2F%C3%B3%zz%").unwrap(), "a b/ó%zz%");
    }
}
