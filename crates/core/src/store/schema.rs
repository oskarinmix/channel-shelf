use rusqlite::{Connection, TransactionBehavior};
use std::time::Duration;

use crate::{Error, Result};

const VERSION: i64 = 2;

pub(super) const V1_SQL: &str = "CREATE TABLE categories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    name_key TEXT NOT NULL UNIQUE
);
CREATE TABLE lists (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    name_key TEXT NOT NULL,
    UNIQUE (category_id, name_key)
);
CREATE TABLE channels (
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT NOT NULL,
    handle TEXT,
    avatar_url TEXT,
    popular_at INTEGER,
    history_at INTEGER
);
CREATE TABLE list_channels (
    list_id INTEGER NOT NULL REFERENCES lists(id) ON DELETE CASCADE,
    channel_id TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    PRIMARY KEY (list_id, channel_id)
) WITHOUT ROWID;
CREATE INDEX channel_lists ON list_channels(channel_id);
CREATE TABLE videos (
    id TEXT PRIMARY KEY NOT NULL,
    channel_id TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    published_at INTEGER NOT NULL,
    kind TEXT NOT NULL,
    views INTEGER,
    views_at INTEGER NOT NULL DEFAULT 0,
    duration INTEGER,
    watched_at INTEGER,
    hidden_at INTEGER,
    later_at INTEGER,
    rss_at INTEGER,
    api_at INTEGER
);
CREATE INDEX channel_videos ON videos(channel_id);
CREATE INDEX watched_videos ON videos(watched_at DESC, id) WHERE watched_at IS NOT NULL;
CREATE INDEX hidden_videos ON videos(hidden_at) WHERE hidden_at IS NOT NULL;
CREATE INDEX later_videos ON videos(later_at) WHERE later_at IS NOT NULL;
CREATE INDEX api_video_age ON videos(api_at, id);
CREATE TABLE settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);";

pub(super) fn initialize(connection: &mut Connection) -> Result<()> {
    connection.busy_timeout(Duration::from_secs(5))?;
    schema_version(connection)?;
    connection.pragma_update(None, "foreign_keys", true)?;

    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = schema_version(&transaction)?;
    if version < 1 {
        transaction.execute_batch(V1_SQL)?;
    }
    if version < 2 {
        transaction.execute_batch(
            "ALTER TABLE channels ADD COLUMN favorite_at INTEGER;
            ALTER TABLE videos ADD COLUMN favorite_at INTEGER;
            CREATE INDEX favorite_channels ON channels(favorite_at) WHERE favorite_at IS NOT NULL;
            CREATE INDEX favorite_videos ON videos(favorite_at) WHERE favorite_at IS NOT NULL;
            CREATE TABLE tags (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                name_key TEXT NOT NULL UNIQUE
            );
            CREATE TABLE channel_tags (
                channel_id TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
                tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
                PRIMARY KEY (channel_id, tag_id)
            ) WITHOUT ROWID;
            CREATE INDEX tag_channels ON channel_tags(tag_id);
            CREATE TABLE video_tags (
                video_id TEXT NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
                tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
                PRIMARY KEY (video_id, tag_id)
            ) WITHOUT ROWID;
            CREATE INDEX tag_videos ON video_tags(tag_id);",
        )?;
    }
    if version < VERSION {
        transaction.pragma_update(None, "user_version", VERSION)?;
    }
    transaction.commit()?;
    connection.query_row("PRAGMA journal_mode = WAL", [], |row| {
        row.get::<_, String>(0)
    })?;
    Ok(())
}

fn schema_version(connection: &Connection) -> Result<i64> {
    let version = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > VERSION {
        return Err(Error::Format(format!(
            "database schema version {version} is newer than supported version {VERSION}"
        )));
    }
    Ok(version)
}
