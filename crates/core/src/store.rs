//! SQLite storage. The only module that knows the schema.

mod restore;
mod schema;
mod tags;
mod videos;

use crate::*;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use std::{
    fs,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

/// Where a batch of videos came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Rss,
    Api,
}

/// Whether a channel leaves the list it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Move,
    Copy,
}

/// When the slower per-channel jobs last finished.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChannelSync {
    pub popular_at: Option<i64>,
    pub history_at: Option<i64>,
}

pub struct Store {
    connection: Mutex<Connection>,
}

impl Store {
    /// Opens or creates the database, applying migrations (`PRAGMA user_version`).
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        Self::initialize(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::initialize(Connection::open_in_memory()?)
    }

    fn initialize(mut connection: Connection) -> Result<Self> {
        schema::initialize(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn write<T>(&self, operation: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut connection = self.lock();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = operation(&transaction)?;
        transaction.commit()?;
        Ok(result)
    }

    /// Categories, lists and channels, each ordered by name (case-insensitive).
    pub fn library(&self) -> Result<Vec<Category>> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let categories = read_library(&transaction)?;
        transaction.commit()?;
        Ok(categories)
    }

    /// Returns the existing category when the name matches, ignoring case and accents.
    pub fn create_category(&self, name: &str) -> Result<i64> {
        self.write(|connection| Ok(ensure_category(connection, name)?.0))
    }

    /// `Error::Duplicate` when the category already has a list with that name.
    pub fn create_list(&self, category: i64, name: &str) -> Result<i64> {
        self.write(|connection| {
            require_row(connection, "SELECT 1 FROM categories WHERE id=?1", category)?;
            let (id, created) = ensure_list(connection, category, name)?;
            if created {
                Ok(id)
            } else {
                Err(Error::Duplicate)
            }
        })
    }

    pub fn rename_category(&self, category: i64, name: &str) -> Result<()> {
        self.rename(
            "SELECT 1 FROM categories WHERE id=?1",
            "UPDATE categories SET name=?2, name_key=?3 WHERE id=?1",
            category,
            name,
        )
    }

    pub fn rename_list(&self, list: i64, name: &str) -> Result<()> {
        self.rename(
            "SELECT 1 FROM lists WHERE id=?1",
            "UPDATE lists SET name=?2, name_key=?3 WHERE id=?1",
            list,
            name,
        )
    }

    fn rename(&self, lookup: &str, update: &str, id: i64, name: &str) -> Result<()> {
        self.write(|connection| {
            require_row(connection, lookup, id)?;
            let (name, key) = normalized_name(name)?;
            connection.execute(update, params![id, name, key])?;
            Ok(())
        })
    }

    /// Deletes the category and its lists.
    pub fn delete_category(&self, category: i64) -> Result<()> {
        self.delete("DELETE FROM categories WHERE id=?1", category)
    }

    pub fn delete_list(&self, list: i64) -> Result<()> {
        self.delete("DELETE FROM lists WHERE id=?1", list)
    }

    fn delete(&self, sql: &str, id: i64) -> Result<()> {
        self.write(|connection| {
            changed(connection.execute(sql, [id])?)?;
            prune_unfollowed(connection)
        })
    }

    /// Stores the channel and puts it in the list. Doing it twice changes nothing.
    /// A `None` handle or avatar never erases a stored one.
    pub fn add_channel(&self, list: i64, channel: &ChannelInfo) -> Result<()> {
        self.write(|connection| {
            require_row(connection, "SELECT 1 FROM lists WHERE id=?1", list)?;
            if !is_channel_id(&channel.id) {
                return Err(Error::BadInput(channel.id.clone()));
            }
            let avatar = channel.avatar_url.as_deref().and_then(trusted_avatar);
            connection.execute(
                "INSERT INTO channels (id, title, handle, avatar_url) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET title=excluded.title,
                    handle=COALESCE(excluded.handle, channels.handle),
                    avatar_url=COALESCE(excluded.avatar_url, channels.avatar_url)",
                params![channel.id, channel.title, channel.handle, avatar],
            )?;
            link_channel(connection, list, &channel.id)?;
            Ok(())
        })
    }

    /// Makes the channel a member of exactly these lists.
    pub fn set_channel_lists(&self, channel: &str, lists: &[i64]) -> Result<()> {
        self.write(|connection| {
            require_channel(connection, channel)?;
            for list in lists {
                require_row(connection, "SELECT 1 FROM lists WHERE id=?1", list)?;
            }
            connection.execute("DELETE FROM list_channels WHERE channel_id=?1", [channel])?;
            for list in lists {
                link_channel(connection, *list, channel)?;
            }
            if lists.is_empty() {
                prune_channel(connection, channel)?;
            }
            Ok(())
        })
    }

    pub fn remove_channel(&self, list: i64, channel: &str) -> Result<()> {
        self.write(|connection| {
            require_row(connection, "SELECT 1 FROM lists WHERE id=?1", list)?;
            require_channel(connection, channel)?;
            connection.execute(
                "DELETE FROM list_channels WHERE list_id=?1 AND channel_id=?2",
                params![list, channel],
            )?;
            prune_channel(connection, channel)
        })
    }

    /// Puts a channel of the list `from` into the list `to`, leaving `from` when
    /// moving. Returns whether anything changed.
    pub fn transfer_channel(
        &self,
        channel: &str,
        from: i64,
        to: i64,
        transfer: Transfer,
    ) -> Result<bool> {
        self.write(|connection| {
            connection
                .query_row(
                    "SELECT 1 FROM list_channels WHERE list_id=?1 AND channel_id=?2",
                    params![from, channel],
                    |_| Ok(()),
                )
                .optional()?
                .ok_or(Error::NotFound)?;
            require_row(connection, "SELECT 1 FROM lists WHERE id=?1", to)?;
            if from == to {
                return Ok(false);
            }
            // Link first so the channel never stops being followed during a move.
            let added = link_channel(connection, to, channel)?;
            if transfer == Transfer::Copy {
                return Ok(added);
            }
            connection.execute(
                "DELETE FROM list_channels WHERE list_id=?1 AND channel_id=?2",
                params![from, channel],
            )?;
            prune_channel(connection, channel)?;
            Ok(true)
        })
    }

    /// Distinct followed channels in the scope. Favourite videos, watch later,
    /// watched and hidden behave like `Scope::All`.
    pub fn channels_in(&self, scope: &Scope) -> Result<Vec<Channel>> {
        read_channels(&self.lock(), scope)
    }

    /// Marks a channel as a favourite. A favourite channel is followed (refreshed,
    /// kept and part of `Scope::All`) even when it is in no list.
    pub fn set_favorite_channel(&self, channel: &str, on: bool, now: i64) -> Result<()> {
        self.write(|connection| {
            changed(connection.execute(
                "UPDATE channels SET favorite_at=?2 WHERE id=?1",
                params![channel, on.then_some(now)],
            )?)?;
            if !on {
                prune_channel(connection, channel)?;
            }
            Ok(())
        })
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .lock()
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    /// `None` removes the setting.
    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        let connection = self.lock();
        match value {
            Some(value) => connection.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![key, value],
            )?,
            None => connection.execute("DELETE FROM settings WHERE key=?1", [key])?,
        };
        Ok(())
    }

    pub fn channel_sync(&self, channel: &str) -> Result<ChannelSync> {
        self.lock()
            .query_row(
                "SELECT popular_at, history_at FROM channels WHERE id=?1",
                [channel],
                |row| {
                    Ok(ChannelSync {
                        popular_at: row.get(0)?,
                        history_at: row.get(1)?,
                    })
                },
            )
            .optional()?
            .ok_or(Error::NotFound)
    }

    // The two times are written apart: another window may be changing the other one.
    // They stay empty if the channel stopped being followed while it was being read.
    pub fn set_popular_at(&self, channel: &str, at: Option<i64>) -> Result<()> {
        changed(self.lock().execute(
            &format!(
                "UPDATE channels SET popular_at=CASE WHEN {FOLLOWED} THEN ?2 ELSE NULL END WHERE id=?1"
            ),
            params![channel, at],
        )?)
    }

    /// `None` makes the next refresh with a key read the whole history again.
    pub fn set_history_at(&self, channel: &str, at: Option<i64>) -> Result<()> {
        changed(self.lock().execute(
            &format!(
                "UPDATE channels SET history_at=CASE WHEN {FOLLOWED} THEN ?2 ELSE NULL END WHERE id=?1"
            ),
            params![channel, at],
        )?)
    }

    #[cfg(test)]
    pub(crate) fn set_channel_sync(&self, channel: &str, sync: ChannelSync) -> Result<()> {
        changed(self.lock().execute(
            "UPDATE channels SET popular_at=?2, history_at=?3 WHERE id=?1",
            params![channel, sync.popular_at, sync.history_at],
        )?)
    }
}

fn require_row(connection: &Connection, sql: &str, id: impl rusqlite::ToSql) -> Result<()> {
    connection
        .query_row(sql, [id], |_| Ok(()))
        .optional()?
        .ok_or(Error::NotFound)
}

fn require_channel(connection: &Connection, channel: &str) -> Result<()> {
    require_row(connection, "SELECT 1 FROM channels WHERE id=?1", channel)
}

fn changed(rows: usize) -> Result<()> {
    if rows == 0 {
        Err(Error::NotFound)
    } else {
        Ok(())
    }
}

fn normalized_name(name: &str) -> Result<(String, String)> {
    let text: String = name
        .chars()
        .filter(|c| !c.is_control() || c.is_whitespace())
        .collect();
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let capped: String = collapsed.chars().take(200).collect();
    let name = capped.trim_end();
    if name.is_empty() {
        return Err(Error::EmptyName);
    }
    Ok((name.to_owned(), feed::fold(name)))
}

pub(crate) fn ensure_category(connection: &Connection, name: &str) -> Result<(i64, bool)> {
    let (name, key) = normalized_name(name)?;
    let created = connection.execute(
        "INSERT INTO categories (name, name_key) VALUES (?1, ?2) ON CONFLICT(name_key) DO NOTHING",
        params![name, key],
    )? != 0;
    let id = connection.query_row(
        "SELECT id FROM categories WHERE name_key=?1",
        [key],
        |row| row.get(0),
    )?;
    Ok((id, created))
}

pub(crate) fn ensure_list(
    connection: &Connection,
    category: i64,
    name: &str,
) -> Result<(i64, bool)> {
    let (name, key) = normalized_name(name)?;
    let created = connection.execute(
        "INSERT INTO lists (category_id, name, name_key) VALUES (?1, ?2, ?3)
         ON CONFLICT(category_id, name_key) DO NOTHING",
        params![category, name, key],
    )? != 0;
    let id = connection.query_row(
        "SELECT id FROM lists WHERE category_id=?1 AND name_key=?2",
        params![category, key],
        |row| row.get(0),
    )?;
    Ok((id, created))
}

pub(crate) fn ensure_channel(
    connection: &Connection,
    id: &str,
    title: &str,
    handle: Option<&str>,
) -> Result<bool> {
    Ok(connection.execute(
        "INSERT INTO channels (id, title, handle) VALUES (?1, ?2, ?3) ON CONFLICT(id) DO NOTHING",
        params![id, title, handle],
    )? != 0)
}

/// Returns whether the channel was not in the list yet.
pub(crate) fn link_channel(connection: &Connection, list: i64, channel: &str) -> Result<bool> {
    Ok(connection.execute(
        "INSERT INTO list_channels (list_id, channel_id) VALUES (?1, ?2)
         ON CONFLICT(list_id, channel_id) DO NOTHING",
        params![list, channel],
    )? != 0)
}

const UNMARKED: &str = "watched_at IS NULL AND hidden_at IS NULL AND later_at IS NULL
    AND favorite_at IS NULL AND NOT EXISTS (SELECT 1 FROM video_tags WHERE video_id=videos.id)";
const FOLLOWED: &str = "(channels.favorite_at IS NOT NULL OR EXISTS
    (SELECT 1 FROM list_channels WHERE channel_id=channels.id))";

fn prune_unfollowed(connection: &Connection) -> Result<()> {
    connection.execute(
        &format!(
            "DELETE FROM videos WHERE {UNMARKED} AND channel_id IN
                 (SELECT id FROM channels WHERE NOT {FOLLOWED})"
        ),
        [],
    )?;
    // Its videos are gone, so they must be read again if the channel comes back.
    connection.execute(
        &format!("UPDATE channels SET popular_at=NULL, history_at=NULL WHERE NOT {FOLLOWED}"),
        [],
    )?;
    connection.execute(
        &format!(
            "DELETE FROM channels WHERE NOT {FOLLOWED}
                 AND NOT EXISTS (SELECT 1 FROM videos WHERE channel_id=channels.id)"
        ),
        [],
    )?;
    tags::prune_tags(connection)
}

fn prune_channel(connection: &Connection, channel: &str) -> Result<()> {
    let unfollowed = connection.execute(
        &format!(
            "UPDATE channels SET popular_at=NULL, history_at=NULL WHERE id=?1 AND NOT {FOLLOWED}"
        ),
        [channel],
    )? != 0;
    if !unfollowed {
        return Ok(());
    }
    connection.execute(
        &format!("DELETE FROM videos WHERE channel_id=?1 AND {UNMARKED}"),
        [channel],
    )?;
    connection.execute(
        "DELETE FROM channels WHERE id=?1 AND NOT EXISTS (SELECT 1 FROM videos WHERE channel_id=?1)",
        [channel],
    )?;
    tags::prune_tags(connection)
}

fn read_library(connection: &Connection) -> Result<Vec<Category>> {
    let mut categories = connection.prepare("SELECT id, name FROM categories ORDER BY name_key")?;
    let mut categories = categories
        .query_map([], |row| {
            Ok(Category {
                id: row.get(0)?,
                name: row.get(1)?,
                lists: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut lists =
        connection.prepare("SELECT id, name FROM lists WHERE category_id=?1 ORDER BY name_key")?;
    for category in &mut categories {
        category.lists = lists
            .query_map([category.id], |row| {
                Ok(List {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    channels: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        for list in &mut category.lists {
            list.channels = read_channels(connection, &Scope::List(list.id))?;
        }
    }
    Ok(categories)
}

const CATEGORY_CHANNELS: &str = "SELECT lc.channel_id FROM lists l
    JOIN list_channels lc ON lc.list_id=l.id WHERE l.category_id=?1";
const LIST_CHANNELS: &str = "SELECT channel_id FROM list_channels WHERE list_id=?1";
const CHANNEL_HAS_TAG: &str =
    "channels.id IN (SELECT channel_id FROM channel_tags WHERE tag_id=?1)";

fn read_channels(connection: &Connection, scope: &Scope) -> Result<Vec<Channel>> {
    let (condition, arguments): (String, &[&dyn rusqlite::ToSql]) = match scope {
        Scope::Category(id) => (format!("id IN ({CATEGORY_CHANNELS})"), &[id]),
        Scope::List(id) => (format!("id IN ({LIST_CHANNELS})"), &[id]),
        Scope::Channel(id) => (format!("id=?1 AND {FOLLOWED}"), &[id]),
        Scope::FavoriteChannels => ("favorite_at IS NOT NULL".into(), &[]),
        Scope::Tag(id) => (format!("{FOLLOWED} AND {CHANNEL_HAS_TAG}"), &[id]),
        Scope::All | Scope::FavoriteVideos | Scope::WatchLater | Scope::Watched | Scope::Hidden => {
            (FOLLOWED.into(), &[])
        }
    };
    let sql = format!(
        "SELECT id, title, handle, avatar_url, favorite_at FROM channels WHERE {condition}"
    );
    let mut statement = connection.prepare_cached(&sql)?;
    let mut channels = statement
        .query_map(arguments, read_channel)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    channels.sort_by_cached_key(|channel| (feed::fold(&channel.title), channel.id.clone()));
    tags::attach_to_channels(connection, &mut channels)?;
    Ok(channels)
}

fn read_channel(row: &Row<'_>) -> rusqlite::Result<Channel> {
    Ok(Channel {
        id: row.get(0)?,
        title: row.get(1)?,
        handle: row.get(2)?,
        avatar_url: row.get(3)?,
        favorite_at: row.get(4)?,
        tags: Vec::new(),
    })
}

pub(crate) use restore::restore_video;

#[cfg(test)]
mod tests;
