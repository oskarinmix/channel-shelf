//! Ordering and text search for a feed.

use crate::{Sort, Video};
use std::cmp::Reverse;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const DAY: i64 = 86_400;
/// Trending only ranks videos published within this window.
pub const TRENDING_WINDOW: i64 = 30 * DAY;

/// Lowercases and strips accents, so "programacion" finds "Programación".
pub fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Keeps videos matching every word in their title, channel title or tags.
/// Words starting with `#` match tag prefixes.
pub fn search(videos: &mut Vec<Video>, search: &str) {
    let folded = fold(search);
    let words: Vec<&str> = folded
        .split_whitespace()
        .filter(|word| *word != "#")
        .collect();
    if words.is_empty() {
        return;
    }
    videos.retain(|video| {
        let titles = fold(&format!("{} {}", video.title, video.channel_title));
        let tags: Vec<_> = video
            .tags
            .iter()
            .chain(&video.channel_tags)
            .map(|tag| fold(tag))
            .collect();
        words.iter().all(|word| {
            if let Some(prefix) = word.strip_prefix('#') {
                tags.iter().any(|tag| tag.starts_with(prefix))
            } else {
                titles.contains(word) || tags.iter().any(|tag| tag.contains(word))
            }
        })
    });
}

/// Views per day since publication. The first day counts as a whole one, so a
/// video that is minutes old does not win on a handful of views.
fn views_per_day(video: &Video, now: i64) -> f64 {
    let days = ((now - video.published_at) as f64 / DAY as f64).max(1.);
    video.views.unwrap_or(0) as f64 / days
}

pub fn sort(videos: &mut Vec<Video>, sort: Sort, now: i64) {
    match sort {
        Sort::Newest => videos.sort_by_key(|video| Reverse(video.published_at)),
        Sort::Oldest => videos.sort_by_key(|video| video.published_at),
        Sort::MostViewed => videos.sort_by_key(|video| Reverse((video.views, video.published_at))),
        Sort::Trending => {
            videos.retain(|video| now - video.published_at <= TRENDING_WINDOW);
            videos.sort_by(|a, b| views_per_day(b, now).total_cmp(&views_per_day(a, now)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VideoKind;

    const NOW: i64 = 1_800_000_000;

    fn video(id: &str, age_days: i64, views: u64) -> Video {
        Video {
            id: id.into(),
            title: format!("Título {id}"),
            channel_id: "c".into(),
            channel_title: "Canal".into(),
            published_at: NOW - age_days * DAY,
            kind: VideoKind::Video,
            views: Some(views),
            views_at: NOW,
            duration: None,
            watched_at: None,
            hidden_at: None,
            later_at: None,
            favorite_at: None,
            tags: Vec::new(),
            channel_tags: Vec::new(),
        }
    }

    fn order(sort_by: Sort) -> Vec<String> {
        let mut videos = vec![
            video("old", 400, 1_000_000),
            video("mid", 10, 50_000),
            video("new", 2, 40_000),
        ];
        sort(&mut videos, sort_by, NOW);
        videos.into_iter().map(|video| video.id).collect()
    }

    #[test]
    fn orders() {
        assert_eq!(order(Sort::Newest), ["new", "mid", "old"]);
        assert_eq!(order(Sort::Oldest), ["old", "mid", "new"]);
        assert_eq!(order(Sort::MostViewed), ["old", "mid", "new"]);
    }

    #[test]
    fn trending_uses_daily_views_and_drops_old_videos() {
        assert_eq!(order(Sort::Trending), ["new", "mid"]);
    }

    #[test]
    fn trending_does_not_inflate_minutes_old_videos() {
        let mut videos = vec![video("fresh", 0, 100), video("week", 7, 7_000)];
        sort(&mut videos, Sort::Trending, NOW);
        assert_eq!(videos[0].id, "week");
    }

    #[test]
    fn search_ignores_case_accents_and_word_order() {
        let mut videos = vec![video("rust", 1, 1), video("go", 1, 1)];
        search(&mut videos, "RUST titulo");
        assert_eq!(videos.len(), 1);
        search(&mut videos, "canal");
        assert_eq!(videos.len(), 1);
        search(&mut videos, "python");
        assert!(videos.is_empty());
    }

    #[test]
    fn plain_words_match_substrings_across_titles_and_tags() {
        let mut tagged = video("rust", 1, 1);
        tagged.tags = vec!["Máquina".into()];
        tagged.channel_tags = vec!["Ciencia de datos".into()];
        let mut videos = vec![tagged, video("rust", 2, 1)];
        search(&mut videos, "quina DATOS canal título rust");
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].tags, ["Máquina"]);
        search(&mut videos, "missing datos");
        assert!(videos.is_empty());
    }

    #[test]
    fn hashtags_match_only_the_start_of_either_kind_of_tag() {
        let mut tagged = video("machine", 1, 1);
        tagged.tags = vec!["Máquina".into()];
        tagged.channel_tags = vec!["Machine learning".into()];
        let mut videos = vec![tagged.clone(), video("machine", 2, 1)];
        search(&mut videos, "# #MÁCHINE");
        assert_eq!(videos, [tagged]);
        search(&mut videos, "#maqui");
        assert_eq!(videos.len(), 1);
        search(&mut videos, "#learning");
        assert!(videos.is_empty());
    }

    #[test]
    fn a_lone_hash_does_not_filter_untagged_videos() {
        let mut videos = vec![video("rust", 1, 1)];
        search(&mut videos, " # # ");
        assert_eq!(videos.len(), 1);
    }
}
