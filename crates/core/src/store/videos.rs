use super::{
    CATEGORY_CHANNELS, CHANNEL_HAS_TAG, FOLLOWED, LIST_CHANNELS, UNMARKED, prune_channel,
    prune_unfollowed, require_row, tags,
};
use crate::{store::Origin, *};
use rusqlite::{Connection, OptionalExtension, Row, ToSql, params};

const DAY: i64 = 86_400;
const WATCHED_LIMIT: i64 = 100;
const VIDEO_FIELDS: &str = "v.id, v.title, v.channel_id, channels.title, v.published_at, v.kind,
    v.views, v.views_at, v.duration, v.watched_at, v.hidden_at, v.later_at,
    v.favorite_at";

impl Store {
    /// The videos of a feed, filtered and sorted. See docs/architecture.md.
    pub fn feed(&self, query: &FeedQuery, now: i64) -> Result<Vec<Video>> {
        let watched = query.scope == Scope::Watched;
        let (condition, arguments, activity): (String, &[&dyn ToSql], bool) = match &query.scope {
            Scope::All => (FOLLOWED.into(), &[], false),
            Scope::Category(id) => (
                format!("v.channel_id IN ({CATEGORY_CHANNELS})"),
                &[id],
                false,
            ),
            Scope::List(id) => (format!("v.channel_id IN ({LIST_CHANNELS})"), &[id], false),
            Scope::Channel(id) => ("v.channel_id=?1".into(), &[id], false),
            Scope::FavoriteChannels => ("channels.favorite_at IS NOT NULL".into(), &[], false),
            Scope::Tag(id) => (
                format!(
                    "({CHANNEL_HAS_TAG} OR v.id IN (SELECT video_id FROM video_tags WHERE tag_id=?1))"
                ),
                &[id],
                false,
            ),
            Scope::FavoriteVideos => ("v.favorite_at IS NOT NULL".into(), &[], true),
            Scope::WatchLater => ("v.later_at IS NOT NULL".into(), &[], true),
            Scope::Watched => ("v.watched_at IS NOT NULL".into(), &[&WATCHED_LIMIT], true),
            Scope::Hidden => ("v.hidden_at IS NOT NULL".into(), &[], true),
        };
        let extra = if watched {
            "ORDER BY v.watched_at DESC, v.id LIMIT ?1"
        } else if activity {
            ""
        } else if query.hide_watched {
            "AND v.hidden_at IS NULL AND v.watched_at IS NULL"
        } else {
            "AND v.hidden_at IS NULL"
        };
        let mut videos = read_videos(&self.lock(), &condition, extra, arguments)?;

        if query.tab != Tab::All {
            videos.retain(|video| {
                matches!(
                    (query.tab, video.kind),
                    (Tab::Videos, VideoKind::Video)
                        | (Tab::Shorts, VideoKind::Short)
                        | (Tab::Live, VideoKind::Live)
                )
            });
        }
        feed::search(&mut videos, &query.search);
        if !watched {
            feed::sort(&mut videos, query.sort, now);
        }
        Ok(videos)
    }

    pub fn set_watched(&self, video: &str, on: bool, now: i64) -> Result<()> {
        self.set_mark(
            "UPDATE videos SET watched_at=?2 WHERE id=?1 RETURNING channel_id",
            video,
            on.then_some(now),
        )
    }

    pub fn set_hidden(&self, video: &str, on: bool, now: i64) -> Result<()> {
        self.set_mark(
            "UPDATE videos SET hidden_at=?2 WHERE id=?1 RETURNING channel_id",
            video,
            on.then_some(now),
        )
    }

    pub fn set_later(&self, video: &str, on: bool, now: i64) -> Result<()> {
        self.set_mark(
            "UPDATE videos SET later_at=?2 WHERE id=?1 RETURNING channel_id",
            video,
            on.then_some(now),
        )
    }

    /// Marks a video as a favourite, which keeps it like any other mark.
    pub fn set_favorite_video(&self, video: &str, on: bool, now: i64) -> Result<()> {
        self.set_mark(
            "UPDATE videos SET favorite_at=?2 WHERE id=?1 RETURNING channel_id",
            video,
            on.then_some(now),
        )
    }

    fn set_mark(&self, sql: &str, video: &str, value: Option<i64>) -> Result<()> {
        self.write(|connection| {
            let channel: String = connection
                .query_row(sql, params![video, value], |row| row.get(0))
                .optional()?
                .ok_or(Error::NotFound)?;
            if value.is_none() {
                prune_channel(connection, &channel)?;
            }
            Ok(())
        })
    }

    /// Forgets every watched mark.
    pub fn clear_history(&self) -> Result<()> {
        self.write(|connection| {
            connection.execute(
                "UPDATE videos SET watched_at=NULL WHERE watched_at IS NOT NULL",
                [],
            )?;
            prune_unfollowed(connection)
        })
    }

    /// Inserts or updates videos; returns how many were new. `None` fields never
    /// erase stored values. `views` also updates `views_at`.
    pub fn upsert_videos(
        &self,
        channel: &str,
        videos: &[VideoInfo],
        origin: Origin,
        now: i64,
    ) -> Result<usize> {
        self.write(|connection| {
            // A refresh can finish after the channel stopped being followed.
            let followed: bool = connection
                .query_row(
                    &format!("SELECT {FOLLOWED} FROM channels WHERE id=?1"),
                    [channel],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or(Error::NotFound)?;
            let mut insert = connection.prepare_cached(
                "INSERT INTO videos (id, channel_id, title, published_at, kind, views, views_at, duration, rss_at, api_at)
                 VALUES (?1, ?2, ?3, ?4, COALESCE(?5, 'video'), ?6, COALESCE(?7, 0), ?8, ?9, ?10)
                 ON CONFLICT(id) DO NOTHING",
            )?;
            let mut update = connection.prepare_cached(
                "UPDATE videos SET title=?3, published_at=?4, kind=COALESCE(?5, kind),
                    views=COALESCE(?6, views), views_at=COALESCE(?7, views_at),
                    duration=COALESCE(?8, duration),
                    rss_at=CASE WHEN rss_at IS NULL OR ?9 > rss_at THEN ?9 ELSE rss_at END,
                    api_at=CASE WHEN api_at IS NULL OR ?10 > api_at THEN ?10 ELSE api_at END
                 WHERE id=?1 AND channel_id=?2",
            )?;
            let rss_at = (origin == Origin::Rss).then_some(now);
            let api_at = (origin == Origin::Api).then_some(now);
            let mut new_count = 0;
            for video in videos {
                if !is_video_id(&video.id) {
                    return Err(Error::BadInput(video.id.clone()));
                }
                let values = params![
                    video.id, channel, video.title, video.published_at,
                    video.kind.map(VideoKind::as_str), video.views.map(encode_views),
                    video.views.map(|_| now), video.duration, rss_at, api_at,
                ];
                if followed && insert.execute(values)? != 0 {
                    new_count += 1;
                } else {
                    update.execute(values)?;
                }
            }
            Ok(new_count)
        })
    }

    /// Videos of followed channels never read through the API, or read more than
    /// 7 days ago; never-read first, then the stalest.
    pub fn videos_needing_details(&self, now: i64, limit: usize) -> Result<Vec<String>> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(&format!(
            "SELECT v.id FROM videos v JOIN channels ON channels.id=v.channel_id
             WHERE (v.api_at IS NULL OR v.api_at < ?1) AND {FOLLOWED}
             ORDER BY v.api_at, v.id LIMIT ?2"
        ))?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let ids = statement.query_map(params![now.saturating_sub(7 * DAY), limit], |row| {
            row.get(0)
        })?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    }

    /// Deletes videos YouTube no longer returns. Those the user marked stay, without
    /// the details that nothing will refresh.
    pub fn remove_missing(&self, videos: &[String]) -> Result<()> {
        self.write(|connection| {
            let mut unique = std::collections::HashSet::new();
            let mut delete = connection
                .prepare_cached(&format!("DELETE FROM videos WHERE id=?1 AND {UNMARKED}"))?;
            let mut clear = connection
                .prepare_cached("UPDATE videos SET views=NULL, duration=NULL WHERE id=?1")?;
            for id in videos.iter().filter(|id| unique.insert(id.as_str())) {
                require_row(connection, "SELECT 1 FROM videos WHERE id=?1", id)?;
                delete.execute([id])?;
                clear.execute([id])?;
            }
            Ok(())
        })
    }

    /// Records that the API was asked about these videos, whatever it answered, so
    /// one it cannot describe is not requested again on every refresh.
    pub fn set_details_read(&self, videos: &[String], now: i64) -> Result<()> {
        self.write(|connection| {
            let mut update =
                connection.prepare_cached("UPDATE videos SET api_at=?2 WHERE id=?1")?;
            for id in videos {
                update.execute(params![id, now])?;
            }
            Ok(())
        })
    }

    /// Deletes unmarked videos whose API data is over 30 days old and that RSS has
    /// not refreshed since. Their channels' history is read again if a key returns.
    /// The other videos lose what came from the API and is that old.
    pub fn purge_stale_api_data(&self, now: i64) -> Result<()> {
        let stale = format!("api_at < ?1 AND (rss_at IS NULL OR rss_at < api_at) AND {UNMARKED}");
        let limit = [now.saturating_sub(30 * DAY)];
        self.write(|connection| {
            connection.execute(
                &format!(
                    "UPDATE channels SET history_at=NULL WHERE history_at IS NOT NULL
                         AND id IN (SELECT channel_id FROM videos WHERE {stale})"
                ),
                limit,
            )?;
            connection.execute(&format!("DELETE FROM videos WHERE {stale}"), limit)?;
            // Only the API gives durations. Version 0.2.0 restored them without
            // `api_at`, so their age is unknown. Views newer than it came from RSS.
            connection.execute(
                "UPDATE videos SET views=NULL WHERE views IS NOT NULL
                     AND (views_at < ?1 AND views_at <= api_at
                          OR api_at IS NULL AND duration IS NOT NULL)",
                limit,
            )?;
            connection.execute(
                "UPDATE videos SET duration=NULL
                     WHERE duration IS NOT NULL AND COALESCE(api_at, 0) < ?1",
                limit,
            )?;
            tags::prune_tags(connection)
        })
    }
}

pub(super) fn marked(connection: &Connection) -> Result<Vec<Video>> {
    read_videos(
        connection,
        &format!("v.id IN (SELECT id FROM videos WHERE NOT ({UNMARKED}))"),
        "ORDER BY v.id",
        &[],
    )
}

fn read_videos(
    connection: &Connection,
    condition: &str,
    extra: &str,
    arguments: &[&dyn ToSql],
) -> Result<Vec<Video>> {
    let sql = format!(
        "SELECT {VIDEO_FIELDS} FROM videos v JOIN channels ON channels.id=v.channel_id WHERE {condition} {extra}"
    );
    let mut statement = connection.prepare_cached(&sql)?;
    let mut videos = statement
        .query_map(arguments, read_video)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    tags::attach_to_videos(connection, &mut videos)?;
    Ok(videos)
}

fn read_video(row: &Row<'_>) -> rusqlite::Result<Video> {
    let kind: String = row.get(5)?;
    Ok(Video {
        id: row.get(0)?,
        title: row.get(1)?,
        channel_id: row.get(2)?,
        channel_title: row.get(3)?,
        published_at: row.get(4)?,
        kind: VideoKind::parse(&kind),
        views: row.get::<_, Option<i64>>(6)?.map(|views| views as u64),
        views_at: row.get(7)?,
        duration: row.get(8)?,
        watched_at: row.get(9)?,
        hidden_at: row.get(10)?,
        later_at: row.get(11)?,
        favorite_at: row.get(12)?,
        tags: Vec::new(),
        channel_tags: Vec::new(),
    })
}

// SQLite integers are signed. The feed sorts the original unsigned values in Rust.
pub(super) fn encode_views(views: u64) -> i64 {
    views as i64
}
