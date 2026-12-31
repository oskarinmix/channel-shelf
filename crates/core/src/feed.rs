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

/// Keeps videos whose title or channel contains every word of `search`.
pub fn search(videos: &mut Vec<Video>, search: &str) {
    let folded = fold(search);
    let words: Vec<&str> = folded.split_whitespace().collect();
    if words.is_empty() {
        return;
    }
    videos.retain(|video| {
        let haystack = fold(&format!("{} {}", video.title, video.channel_title));
        words.iter().all(|word| haystack.contains(word))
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
}
