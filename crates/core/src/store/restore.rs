//! Puts what a backup holds back into the store.

use super::{ensure_channel, read_channel, read_library, tags, videos};
use crate::*;
use rusqlite::{Connection, OptionalExtension, params};

impl Store {
    pub(crate) fn backup_data(&self) -> Result<(Vec<Category>, Vec<Video>, Vec<Channel>)> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let categories = read_library(&transaction)?;
        let videos = videos::marked(&transaction)?;
        let mut channels = {
            let mut statement = transaction.prepare(
                "SELECT id, title, handle, avatar_url, favorite_at FROM channels c
                 WHERE favorite_at IS NOT NULL
                    OR EXISTS (SELECT 1 FROM channel_tags WHERE channel_id=c.id)
                 ORDER BY id",
            )?;
            statement
                .query_map([], read_channel)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        tags::attach_to_channels(&transaction, &mut channels)?;
        transaction.commit()?;
        Ok((categories, videos, channels))
    }

    pub(crate) fn restore_channel(
        connection: &Connection,
        channel: &Channel,
    ) -> Result<(bool, bool)> {
        let created = ensure_channel(
            connection,
            &channel.id,
            &channel.title,
            channel.handle.as_deref(),
        )?;
        let restored = if let Some(at) = channel.favorite_at {
            connection.execute(
                "UPDATE channels SET favorite_at=?2 WHERE id=?1 AND favorite_at IS NULL",
                params![channel.id, at],
            )? != 0
        } else {
            false
        };
        Ok((created, restored))
    }

    pub(crate) fn discard_orphan_channel(connection: &Connection, id: &str) -> Result<bool> {
        Ok(connection.execute(
            "DELETE FROM channels WHERE id=?1 AND favorite_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM list_channels WHERE channel_id=?1)
                AND NOT EXISTS (SELECT 1 FROM videos WHERE channel_id=?1)",
            [id],
        )? != 0)
    }

    pub(crate) fn restore_channel_tags(connection: &Connection, channel: &Channel) -> Result<bool> {
        restore_tags(
            connection,
            TagTarget::Channel(channel.id.clone()),
            &channel.tags,
        )
    }
}

pub(crate) fn restore_video(connection: &Connection, video: &Video) -> Result<(bool, bool)> {
    let owner: Option<String> = connection
        .query_row(
            "SELECT channel_id FROM videos WHERE id=?1",
            [&video.id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(owner) = owner {
        if owner != video.channel_id {
            return Ok((false, false));
        }
        let restored = connection.execute(
            "UPDATE videos SET watched_at=COALESCE(watched_at, ?2),
                hidden_at=COALESCE(hidden_at, ?3), later_at=COALESCE(later_at, ?4),
                favorite_at=COALESCE(favorite_at, ?5)
             WHERE id=?1 AND ((watched_at IS NULL AND ?2 IS NOT NULL)
                OR (hidden_at IS NULL AND ?3 IS NOT NULL) OR (later_at IS NULL AND ?4 IS NOT NULL)
                OR (favorite_at IS NULL AND ?5 IS NOT NULL))",
            params![
                video.id,
                video.watched_at,
                video.hidden_at,
                video.later_at,
                video.favorite_at
            ],
        )? != 0;
        let tags_restored =
            restore_tags(connection, TagTarget::Video(video.id.clone()), &video.tags)?;
        return Ok((false, restored || tags_restored));
    }

    let channel_created =
        ensure_channel(connection, &video.channel_id, &video.channel_title, None)?;
    connection.execute(
        "INSERT INTO videos (id, channel_id, title, published_at, kind, views, views_at, duration,
                watched_at, hidden_at, later_at, favorite_at, api_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            video.id,
            video.channel_id,
            video.title,
            video.published_at,
            video.kind.as_str(),
            video.views.map(videos::encode_views),
            video.views_at,
            video.duration,
            video.watched_at,
            video.hidden_at,
            video.later_at,
            video.favorite_at,
            // Only the API gives durations, and its data expires.
            video.duration.map(|_| video.views_at),
        ],
    )?;
    let tags_restored = restore_tags(connection, TagTarget::Video(video.id.clone()), &video.tags)?;
    if !tags_restored
        && [
            video.watched_at,
            video.hidden_at,
            video.later_at,
            video.favorite_at,
        ]
        .iter()
        .all(Option::is_none)
    {
        // A tag-only record may have contained no usable tag names.
        connection.execute("DELETE FROM videos WHERE id=?1", [&video.id])?;
        if channel_created {
            Store::discard_orphan_channel(connection, &video.channel_id)?;
        }
        return Ok((false, false));
    }
    Ok((channel_created, true))
}

fn restore_tags(connection: &Connection, target: TagTarget, names: &[String]) -> Result<bool> {
    let mut restored = false;
    for name in names {
        match tags::add_tag(connection, &target, name) {
            Ok(added) => restored |= added,
            Err(Error::EmptyName) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(restored)
}
