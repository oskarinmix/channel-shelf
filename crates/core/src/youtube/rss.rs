//! The public Atom feeds.

use crate::{Error, Result, VideoInfo, VideoKind, is_video_id};
use roxmltree::Node;

pub(crate) struct Feed {
    pub title: Option<String>,
    /// The kind is only known for Shorts, from their link.
    pub videos: Vec<VideoInfo>,
}

pub(crate) fn url(query: &str, id: &str) -> String {
    format!("https://www.youtube.com/feeds/videos.xml?{query}={id}")
}

pub(crate) fn parse(xml: &str) -> Result<Feed> {
    let document =
        roxmltree::Document::parse(xml).map_err(|error| Error::Format(format!("feed: {error}")))?;
    let root = document.root_element();
    if root.tag_name().name() != "feed" {
        return Err(Error::Format("not a video feed".into()));
    }
    Ok(Feed {
        title: child_text(root, "title"),
        videos: root
            .children()
            .filter(|node| node.tag_name().name() == "entry")
            .filter_map(entry)
            .collect(),
    })
}

fn child_text(node: Node, name: &str) -> Option<String> {
    let text = node
        .children()
        .find(|child| child.tag_name().name() == name)?
        .text()?
        .trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn entry(entry: Node) -> Option<VideoInfo> {
    let id = child_text(entry, "videoId").filter(|id| is_video_id(id))?;
    let published: jiff::Timestamp = child_text(entry, "published")?.parse().ok()?;
    let short = entry
        .children()
        .filter_map(|child| child.attribute("href"))
        .any(|link| link.contains("/shorts/"));
    Some(VideoInfo {
        id,
        title: child_text(entry, "title").unwrap_or_default(),
        published_at: published.as_second(),
        kind: short.then_some(VideoKind::Short),
        views: entry
            .descendants()
            .find(|node| node.tag_name().name() == "statistics")
            .and_then(|node| node.attribute("views"))
            .and_then(|views| views.parse().ok()),
        duration: None,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A feed in the shape YouTube serves, one entry per `(id, is_short, views)`.
    pub(crate) fn feed(entries: &[(&str, bool, Option<u64>)]) -> String {
        let entries: String = entries
            .iter()
            .map(|(id, short, views)| {
                let path = if *short { "shorts/" } else { "watch?v=" };
                let views = views.map_or_else(String::new, |views| {
                    format!(
                        "<media:community><media:statistics views=\"{views}\"/></media:community>"
                    )
                });
                format!(
                    "<entry><yt:videoId>{id}</yt:videoId><title>T &amp; {id}</title>\
                     <link rel=\"alternate\" href=\"https://www.youtube.com/{path}{id}\"/>\
                     <author><name>Someone</name></author>\
                     <published>2026-12-22T20:12:56+00:00</published>\
                     <media:group><media:title>other</media:title>{views}</media:group></entry>"
                )
            })
            .collect();
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
             <feed xmlns:yt=\"http://www.youtube.com/xml/schemas/2015\" \
             xmlns:media=\"http://search.yahoo.com/mrss/\" xmlns=\"http://www.w3.org/2005/Atom\">\
             <yt:channelId>sBjURrPoezykLs9EqgamOA</yt:channelId>\
             <title>The channel</title>{entries}</feed>"
        )
    }

    #[test]
    fn reads_entries() {
        let feed = parse(&feed(&[
            ("aaaaaaaaaaa", false, Some(42)),
            ("bbbbbbbbbbb", true, None),
            ("bad id", false, Some(1)),
        ]))
        .unwrap();
        assert_eq!(feed.title.as_deref(), Some("The channel"));
        assert_eq!(
            feed.videos,
            [
                VideoInfo {
                    id: "aaaaaaaaaaa".into(),
                    title: "T & aaaaaaaaaaa".into(),
                    published_at: 1_797_970_376,
                    kind: None,
                    views: Some(42),
                    duration: None,
                },
                VideoInfo {
                    id: "bbbbbbbbbbb".into(),
                    title: "T & bbbbbbbbbbb".into(),
                    published_at: 1_797_970_376,
                    kind: Some(VideoKind::Short),
                    views: None,
                    duration: None,
                },
            ]
        );
    }

    #[test]
    fn rejects_what_is_not_a_feed() {
        for xml in [
            "",
            "<feed><entry>",
            "<html><body/></html>",
            "<!DOCTYPE feed [<!ENTITY a \"b\">]><feed>&a;</feed>",
        ] {
            assert!(matches!(parse(xml), Err(Error::Format(_))), "{xml}");
        }
    }
}
