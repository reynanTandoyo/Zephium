//! Fork-owned (Ask Zephium v2, T-551): the chats that live until the person
//! deletes them. A session row, its messages (one JSON text per row), its
//! compaction checkpoints and its open-tab position live in `fork.sqlite`
//! (`FORK_META` v8, `assist_sessions_v8.sql`), keyed by profile and chat id.
//! The title, pin, AI app and model stay in `assist_chat_meta` (v6).
//!
//! Plain functions on a `Connection`, like the other fork caches. Every input is
//! bounded here; a refused input returns `false`, `Refused` or an empty answer
//! and changes nothing. Nothing is evicted: only `delete_session`,
//! `delete_profile` and `clear_since` remove rows. A save that would pass a
//! bound returns `Full` and leaves the database as it was.

use rusqlite::{params, Connection, OptionalExtension};

use crate::mail_cache::CacheResult;

/// Most sessions one profile may store.
pub const MAX_SESSIONS_PER_PROFILE: i64 = 10_000;
/// Most messages one session may store.
pub const MAX_MESSAGES_PER_SESSION: u32 = 200_000;
/// Most chats one profile may keep open as tabs.
pub const MAX_OPEN_TABS: i64 = 24;
/// Largest stored message, in bytes.
pub const MAX_MESSAGE_BYTES: usize = 1_048_576;
/// Largest checkpoint summary, in bytes.
pub const MAX_SUMMARY_BYTES: usize = 16_384;
/// Most messages one load returns: the newest ones of the chat.
pub const MAX_LOAD_MESSAGES: u32 = 2_000;
/// Most rows one history listing returns.
pub const MAX_HISTORY_ROWS: u32 = 1_000;
/// Most chat ids `all_ids` returns.
pub const MAX_ALL_IDS: i64 = 200_000;

/// Longest title, in bytes.
const MAX_TITLE_BYTES: usize = 200;
/// Longest space, in bytes.
const MAX_SPACE_BYTES: usize = 128;
/// Longest profile id, in bytes.
const MAX_PROFILE_BYTES: usize = 64;
/// Longest chat id, in bytes.
const MAX_CHAT_ID_BYTES: usize = 40;
/// Longest CLI session id, in ASCII bytes.
pub const MAX_CLI_SESSION_ID_BYTES: usize = 128;
/// Highest open-tab position the schema allows.
const MAX_TAB_POSITION: i64 = 1023;

/// One chat, without its messages.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionRow {
    /// The chat id.
    pub chat_id: String,
    /// The Space the chat was last used in.
    pub space: String,
    /// The chat title.
    pub title: String,
    /// Creation time, in milliseconds since the Unix epoch.
    pub created_ms: i64,
    /// Last change, in milliseconds since the Unix epoch.
    pub updated_ms: i64,
    /// Position in the open-tab strip; `None` when the tab is closed.
    pub tab_pos: Option<u16>,
    /// `always_ask` or `always_allow`; `None` when no mode was stored.
    pub permission_mode: Option<String>,
    /// How many messages the chat stores.
    pub message_count: u32,
}

/// A compaction checkpoint: the summary stands in for the first `up_to_idx`
/// messages of the chat.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkpoint {
    /// Messages, counted from the start of the chat, that the summary replaces.
    pub up_to_idx: u32,
    /// The summary (at most [`MAX_SUMMARY_BYTES`]).
    pub summary: String,
    /// Tokens the summary stands for.
    pub tokens: u32,
    /// Creation time, in milliseconds since the Unix epoch.
    pub created_ms: i64,
}

/// A chat opened from the store.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Loaded {
    /// The chat's row.
    pub row: SessionRow,
    /// The index, within the whole chat, of the first message in `messages`.
    pub first_idx: u32,
    /// The newest messages (at most [`MAX_LOAD_MESSAGES`]), as stored JSON.
    pub messages: Vec<String>,
    /// The latest checkpoint, if any.
    pub checkpoint: Option<Checkpoint>,
}

/// The Space and title a chat is saved with.
#[derive(Clone, Copy, Debug)]
pub struct Labels<'a> {
    /// The Space the chat was used in (at most 128 bytes).
    pub space: &'a str,
    /// The chat title (at most 200 bytes, no control characters).
    pub title: &'a str,
}

/// The outcome of saving messages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveOutcome {
    /// The messages are stored.
    Saved,
    /// Refused because an input is out of bounds or the write would rewrite
    /// messages the latest checkpoint covers. Nothing changed.
    Refused,
    /// Refused because a bound would be passed. Nothing changed and nothing was
    /// evicted.
    Full,
}

fn valid_profile(profile: &str) -> bool {
    (1..=MAX_PROFILE_BYTES).contains(&profile.len())
}

fn valid_chat(chat: &str) -> bool {
    (1..=MAX_CHAT_ID_BYTES).contains(&chat.len())
        && chat
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn clean_text(value: &str, limit: usize) -> bool {
    value.len() <= limit && !value.chars().any(char::is_control)
}

/// Bounded ASCII id for external CLI session resume (never logged).
pub fn valid_cli_session_id(id: &str) -> bool {
    (1..=MAX_CLI_SESSION_ID_BYTES).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

/// Stores `cli_session_id` on `assist_chat_meta` for non-mail, non-private chats.
pub fn set_cli_session_id(
    conn: &Connection,
    profile: &str,
    chat: &str,
    cli_session_id: &str,
    is_mail: bool,
    is_private: bool,
) -> CacheResult<bool> {
    if is_mail
        || is_private
        || !valid_profile(profile)
        || !valid_chat(chat)
        || !valid_cli_session_id(cli_session_id)
    {
        return Ok(false);
    }
    conn.prepare_cached(
        "INSERT INTO assist_chat_meta(profile_id, chat_id, cli_session_id)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(profile_id, chat_id) DO UPDATE SET cli_session_id = excluded.cli_session_id",
    )?
    .execute(params![profile, chat, cli_session_id])?;
    Ok(true)
}

/// Returns the stored `cli_session_id` for `(profile, chat)`, if any.
pub fn cli_session_id(conn: &Connection, profile: &str, chat: &str) -> CacheResult<Option<String>> {
    if !valid_profile(profile) || !valid_chat(chat) {
        return Ok(None);
    }
    let found: Option<String> = conn
        .prepare_cached(
            "SELECT cli_session_id FROM assist_chat_meta WHERE profile_id = ?1 AND chat_id = ?2",
        )?
        .query_row(params![profile, chat], |row| row.get(0))
        .optional()?;
    Ok(found.filter(|s| !s.is_empty()))
}

/// Clears any stored `cli_session_id` for `(profile, chat)`.
pub fn clear_cli_session_id(conn: &Connection, profile: &str, chat: &str) -> CacheResult<bool> {
    if !valid_profile(profile) || !valid_chat(chat) {
        return Ok(false);
    }
    let changed = conn
        .prepare_cached(
            "UPDATE assist_chat_meta SET cli_session_id = '' WHERE profile_id = ?1 AND chat_id = ?2",
        )?
        .execute(params![profile, chat])?;
    Ok(changed > 0)
}

fn row_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<SessionRow> {
    let tab: Option<i64> = row.get(5)?;
    let count: i64 = row.get(7)?;
    Ok(SessionRow {
        chat_id: row.get(0)?,
        space: row.get(1)?,
        title: row.get(2)?,
        created_ms: row.get(3)?,
        updated_ms: row.get(4)?,
        tab_pos: tab.and_then(|position| u16::try_from(position).ok()),
        permission_mode: row.get(6)?,
        message_count: u32::try_from(count).unwrap_or(0),
    })
}

fn session_row(conn: &Connection, profile: &str, chat: &str) -> CacheResult<Option<SessionRow>> {
    conn.query_row(
        "SELECT chat_id, space, title, created_ms, updated_ms, tab_pos, permission_mode,
                message_count
         FROM assist_sessions WHERE profile_id = ?1 AND chat_id = ?2",
        params![profile, chat],
        row_from,
    )
    .optional()
}

/// The stored message count, or `None` when the chat does not exist.
fn stored_count(conn: &Connection, profile: &str, chat: &str) -> CacheResult<Option<u32>> {
    let count: Option<i64> = conn
        .query_row(
            "SELECT message_count FROM assist_sessions WHERE profile_id = ?1 AND chat_id = ?2",
            params![profile, chat],
            |row| row.get(0),
        )
        .optional()?;
    Ok(count.map(|count| u32::try_from(count).unwrap_or(0)))
}

/// The stored message bodies of a chat from `from_idx` on, in order.
fn stored_bodies(
    conn: &Connection,
    profile: &str,
    chat: &str,
    from_idx: u32,
) -> CacheResult<Vec<String>> {
    let mut statement = conn.prepare_cached(
        "SELECT body FROM assist_messages
         WHERE profile_id = ?1 AND chat_id = ?2 AND idx >= ?3 ORDER BY idx",
    )?;
    let bodies = statement
        .query_map(params![profile, chat, from_idx], |row| row.get(0))?
        .collect::<CacheResult<Vec<String>>>()?;
    Ok(bodies)
}

fn latest_checkpoint(
    conn: &Connection,
    profile: &str,
    chat: &str,
) -> CacheResult<Option<Checkpoint>> {
    conn.query_row(
        "SELECT up_to_idx, summary, tokens, created_ms FROM assist_compactions
         WHERE profile_id = ?1 AND chat_id = ?2 ORDER BY up_to_idx DESC LIMIT 1",
        params![profile, chat],
        |row| {
            let up_to: i64 = row.get(0)?;
            let tokens: i64 = row.get(2)?;
            Ok(Checkpoint {
                up_to_idx: u32::try_from(up_to).unwrap_or(0),
                summary: row.get(1)?,
                tokens: u32::try_from(tokens).unwrap_or(0),
                created_ms: row.get(3)?,
            })
        },
    )
    .optional()
}

/// Stores `bodies` from index `from_idx` on, replacing any stored message from
/// that index, and sets the chat's space and title. Creates the chat when it is
/// missing (refused as `Full` past the per-profile session bound).
///
/// Refused, with nothing changed, when `from_idx` is past the stored count, when
/// it starts before the latest checkpoint's `up_to_idx` (the summary would then
/// describe messages that changed), when an input is out of bounds. `Full` when
/// the result would pass [`MAX_MESSAGES_PER_SESSION`] or the profile already
/// holds [`MAX_SESSIONS_PER_PROFILE`] chats.
pub fn save_messages(
    conn: &Connection,
    profile: &str,
    chat: &str,
    labels: Labels<'_>,
    now_ms: i64,
    from_idx: u32,
    bodies: &[String],
) -> CacheResult<SaveOutcome> {
    let Labels { space, title } = labels;
    if !valid_profile(profile)
        || !valid_chat(chat)
        || !clean_text(space, MAX_SPACE_BYTES)
        || !clean_text(title, MAX_TITLE_BYTES)
        || bodies.iter().any(|body| body.len() > MAX_MESSAGE_BYTES)
    {
        return Ok(SaveOutcome::Refused);
    }
    let tx = conn.unchecked_transaction()?;
    let current = stored_count(&tx, profile, chat)?;
    let count = current.unwrap_or(0);
    if from_idx > count {
        return Ok(SaveOutcome::Refused);
    }
    let checkpoint = latest_checkpoint(&tx, profile, chat)?;
    if checkpoint.is_some_and(|checkpoint| from_idx < checkpoint.up_to_idx) {
        return Ok(SaveOutcome::Refused);
    }
    let added = u32::try_from(bodies.len()).unwrap_or(u32::MAX);
    let total = from_idx.saturating_add(added);
    if total > MAX_MESSAGES_PER_SESSION {
        return Ok(SaveOutcome::Full);
    }
    if current.is_none() {
        let sessions: i64 = tx.query_row(
            "SELECT count(*) FROM assist_sessions WHERE profile_id = ?1",
            params![profile],
            |row| row.get(0),
        )?;
        if sessions >= MAX_SESSIONS_PER_PROFILE {
            return Ok(SaveOutcome::Full);
        }
        tx.execute(
            "INSERT INTO assist_sessions(profile_id, chat_id, space, title, created_ms,
                 updated_ms, message_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, 0)",
            params![profile, chat, space, title, now_ms],
        )?;
    }
    // Writing back what the store already holds (a chat opened again rewrites
    // its last messages) keeps the chat's time: its age follows its last
    // change, not the last look at it (T-803).
    if current == Some(total) && stored_bodies(&tx, profile, chat, from_idx)? == bodies {
        tx.execute(
            "UPDATE assist_sessions SET space = ?3, title = ?4
             WHERE profile_id = ?1 AND chat_id = ?2",
            params![profile, chat, space, title],
        )?;
        tx.commit()?;
        return Ok(SaveOutcome::Saved);
    }
    tx.execute(
        "DELETE FROM assist_messages WHERE profile_id = ?1 AND chat_id = ?2 AND idx >= ?3",
        params![profile, chat, from_idx],
    )?;
    {
        let mut insert = tx.prepare_cached(
            "INSERT INTO assist_messages(profile_id, chat_id, idx, body)
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (offset, body) in bodies.iter().enumerate() {
            let idx = from_idx.saturating_add(u32::try_from(offset).unwrap_or(u32::MAX));
            insert.execute(params![profile, chat, idx, body])?;
        }
    }
    tx.execute(
        "UPDATE assist_sessions SET space = ?3, title = ?4, updated_ms = ?5,
             message_count = ?6
         WHERE profile_id = ?1 AND chat_id = ?2",
        params![profile, chat, space, title, now_ms, total],
    )?;
    tx.commit()?;
    Ok(SaveOutcome::Saved)
}

/// One chat with its newest [`MAX_LOAD_MESSAGES`] messages and its latest
/// checkpoint; `None` when the chat does not exist.
pub fn load(conn: &Connection, profile: &str, chat: &str) -> CacheResult<Option<Loaded>> {
    if !valid_profile(profile) || !valid_chat(chat) {
        return Ok(None);
    }
    let Some(row) = session_row(conn, profile, chat)? else {
        return Ok(None);
    };
    let first_idx = row.message_count.saturating_sub(MAX_LOAD_MESSAGES);
    let mut statement = conn.prepare_cached(
        "SELECT body FROM assist_messages
         WHERE profile_id = ?1 AND chat_id = ?2 AND idx >= ?3 ORDER BY idx",
    )?;
    let messages = statement
        .query_map(params![profile, chat, first_idx], |row| row.get(0))?
        .collect::<CacheResult<Vec<String>>>()?;
    let checkpoint = latest_checkpoint(conn, profile, chat)?;
    Ok(Some(Loaded {
        row,
        first_idx,
        messages,
        checkpoint,
    }))
}

/// The chats with an open tab, in tab order.
pub fn list_open(conn: &Connection, profile: &str) -> CacheResult<Vec<SessionRow>> {
    if !valid_profile(profile) {
        return Ok(Vec::new());
    }
    let mut statement = conn.prepare_cached(
        "SELECT chat_id, space, title, created_ms, updated_ms, tab_pos, permission_mode,
                message_count
         FROM assist_sessions
         WHERE profile_id = ?1 AND tab_pos IS NOT NULL
         ORDER BY tab_pos",
    )?;
    let rows = statement
        .query_map(params![profile], row_from)?
        .collect::<CacheResult<Vec<SessionRow>>>()?;
    Ok(rows)
}

/// The newest `limit` chats of the profile, newest first; `limit` is capped at
/// [`MAX_HISTORY_ROWS`].
pub fn list_history(conn: &Connection, profile: &str, limit: u32) -> CacheResult<Vec<SessionRow>> {
    if !valid_profile(profile) {
        return Ok(Vec::new());
    }
    let limit = i64::from(limit.min(MAX_HISTORY_ROWS));
    let mut statement = conn.prepare_cached(
        "SELECT chat_id, space, title, created_ms, updated_ms, tab_pos, permission_mode,
                message_count
         FROM assist_sessions
         WHERE profile_id = ?1
         ORDER BY updated_ms DESC
         LIMIT ?2",
    )?;
    let rows = statement
        .query_map(params![profile, limit], row_from)?
        .collect::<CacheResult<Vec<SessionRow>>>()?;
    Ok(rows)
}

/// Opens (`open` true) or closes the chat's tab. Opening appends after the last
/// position, and refuses with `false` when 24 tabs are open or the chat is
/// missing; opening an open tab keeps its place. Closing sets the position to
/// NULL and moves the later tabs up by one.
pub fn set_tab(conn: &Connection, profile: &str, chat: &str, open: bool) -> CacheResult<bool> {
    if !valid_profile(profile) || !valid_chat(chat) {
        return Ok(false);
    }
    let tx = conn.unchecked_transaction()?;
    let Some(current) = tx
        .query_row(
            "SELECT tab_pos FROM assist_sessions WHERE profile_id = ?1 AND chat_id = ?2",
            params![profile, chat],
            |row| row.get::<_, Option<i64>>(0),
        )
        .optional()?
    else {
        return Ok(false);
    };
    if open {
        if current.is_some() {
            return Ok(true);
        }
        let open_count: i64 = tx.query_row(
            "SELECT count(*) FROM assist_sessions WHERE profile_id = ?1 AND tab_pos IS NOT NULL",
            params![profile],
            |row| row.get(0),
        )?;
        if open_count >= MAX_OPEN_TABS {
            return Ok(false);
        }
        let last: Option<i64> = tx.query_row(
            "SELECT max(tab_pos) FROM assist_sessions WHERE profile_id = ?1",
            params![profile],
            |row| row.get(0),
        )?;
        let position = last.map_or(0, |last| last + 1);
        if position > MAX_TAB_POSITION {
            return Ok(false);
        }
        tx.execute(
            "UPDATE assist_sessions SET tab_pos = ?3 WHERE profile_id = ?1 AND chat_id = ?2",
            params![profile, chat, position],
        )?;
    } else if let Some(closed) = current {
        tx.execute(
            "UPDATE assist_sessions SET tab_pos = NULL WHERE profile_id = ?1 AND chat_id = ?2",
            params![profile, chat],
        )?;
        tx.execute(
            "UPDATE assist_sessions SET tab_pos = tab_pos - 1
             WHERE profile_id = ?1 AND tab_pos > ?2",
            params![profile, closed],
        )?;
    }
    tx.commit()?;
    Ok(true)
}

/// Moves an open tab to position `to_pos` (0 is the first), renumbering the
/// others. `false` when the chat has no open tab or the position is past the
/// last tab.
pub fn move_tab(conn: &Connection, profile: &str, chat: &str, to_pos: u16) -> CacheResult<bool> {
    if !valid_profile(profile) || !valid_chat(chat) {
        return Ok(false);
    }
    let tx = conn.unchecked_transaction()?;
    let mut statement = tx.prepare(
        "SELECT chat_id FROM assist_sessions
         WHERE profile_id = ?1 AND tab_pos IS NOT NULL ORDER BY tab_pos",
    )?;
    let mut order = statement
        .query_map(params![profile], |row| row.get::<_, String>(0))?
        .collect::<CacheResult<Vec<String>>>()?;
    drop(statement);
    let Some(from) = order.iter().position(|id| id == chat) else {
        return Ok(false);
    };
    let to = usize::from(to_pos);
    if to >= order.len() {
        return Ok(false);
    }
    let moved = order.remove(from);
    order.insert(to, moved);
    for (position, id) in order.iter().enumerate() {
        let position = i64::try_from(position).unwrap_or(MAX_TAB_POSITION);
        tx.execute(
            "UPDATE assist_sessions SET tab_pos = ?3 WHERE profile_id = ?1 AND chat_id = ?2",
            params![profile, id, position],
        )?;
    }
    tx.commit()?;
    Ok(true)
}

/// Stores the chat's permission mode. Only `always_ask` and `always_allow` are
/// accepted.
pub fn set_permission_mode(
    conn: &Connection,
    profile: &str,
    chat: &str,
    mode: &str,
) -> CacheResult<bool> {
    if !valid_profile(profile)
        || !valid_chat(chat)
        || !matches!(mode, "always_ask" | "always_allow")
    {
        return Ok(false);
    }
    let changed = conn.execute(
        "UPDATE assist_sessions SET permission_mode = ?3 WHERE profile_id = ?1 AND chat_id = ?2",
        params![profile, chat, mode],
    )?;
    Ok(changed == 1)
}

/// Stores a compaction checkpoint. Refused (`false`, nothing changed) when
/// `up_to_idx` is past the stored messages or not past the latest checkpoint,
/// or when the summary is over [`MAX_SUMMARY_BYTES`].
pub fn save_checkpoint(
    conn: &Connection,
    profile: &str,
    chat: &str,
    up_to_idx: u32,
    summary: &str,
    tokens: u32,
    now_ms: i64,
) -> CacheResult<bool> {
    if !valid_profile(profile)
        || !valid_chat(chat)
        || summary.len() > MAX_SUMMARY_BYTES
        || up_to_idx > MAX_MESSAGES_PER_SESSION
    {
        return Ok(false);
    }
    let tx = conn.unchecked_transaction()?;
    let Some(count) = stored_count(&tx, profile, chat)? else {
        return Ok(false);
    };
    if up_to_idx > count {
        return Ok(false);
    }
    if latest_checkpoint(&tx, profile, chat)?.is_some_and(|old| up_to_idx <= old.up_to_idx) {
        return Ok(false);
    }
    tx.execute(
        "INSERT INTO assist_compactions(profile_id, chat_id, up_to_idx, summary, tokens,
             created_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![profile, chat, up_to_idx, summary, tokens, now_ms],
    )?;
    tx.commit()?;
    Ok(true)
}

/// Deletes one chat with its messages, checkpoints and `assist_chat_meta` row.
/// The children are deleted by hand as well as by cascade, so the result does
/// not depend on the connection's foreign-key setting.
pub fn delete_session(conn: &Connection, profile: &str, chat: &str) -> CacheResult<bool> {
    if !valid_profile(profile) || !valid_chat(chat) {
        return Ok(false);
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM assist_compactions WHERE profile_id = ?1 AND chat_id = ?2",
        params![profile, chat],
    )?;
    tx.execute(
        "DELETE FROM assist_messages WHERE profile_id = ?1 AND chat_id = ?2",
        params![profile, chat],
    )?;
    tx.execute(
        "DELETE FROM assist_chat_meta WHERE profile_id = ?1 AND chat_id = ?2",
        params![profile, chat],
    )?;
    let removed = tx.execute(
        "DELETE FROM assist_sessions WHERE profile_id = ?1 AND chat_id = ?2",
        params![profile, chat],
    )?;
    tx.commit()?;
    Ok(removed == 1)
}

/// Deletes every chat of one profile, with its metadata. Returns how many chats
/// were removed.
pub fn delete_profile(conn: &Connection, profile: &str) -> CacheResult<usize> {
    if !valid_profile(profile) {
        return Ok(0);
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM assist_compactions WHERE profile_id = ?1",
        params![profile],
    )?;
    tx.execute(
        "DELETE FROM assist_messages WHERE profile_id = ?1",
        params![profile],
    )?;
    tx.execute(
        "DELETE FROM assist_chat_meta WHERE profile_id = ?1",
        params![profile],
    )?;
    let removed = tx.execute(
        "DELETE FROM assist_sessions WHERE profile_id = ?1",
        params![profile],
    )?;
    tx.commit()?;
    Ok(removed)
}

/// Deletes the chats of one profile last changed at or after `since_ms` (every
/// chat when `None`), with their messages, checkpoints and metadata. Returns how
/// many chats were removed. Other profiles and older chats are untouched.
pub fn clear_since(conn: &Connection, profile: &str, since_ms: Option<i64>) -> CacheResult<usize> {
    if !valid_profile(profile) {
        return Ok(0);
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM assist_compactions WHERE profile_id = ?1 AND chat_id IN (
             SELECT chat_id FROM assist_sessions
             WHERE profile_id = ?1 AND (?2 IS NULL OR updated_ms >= ?2))",
        params![profile, since_ms],
    )?;
    tx.execute(
        "DELETE FROM assist_messages WHERE profile_id = ?1 AND chat_id IN (
             SELECT chat_id FROM assist_sessions
             WHERE profile_id = ?1 AND (?2 IS NULL OR updated_ms >= ?2))",
        params![profile, since_ms],
    )?;
    tx.execute(
        "DELETE FROM assist_chat_meta WHERE profile_id = ?1 AND chat_id IN (
             SELECT chat_id FROM assist_sessions
             WHERE profile_id = ?1 AND (?2 IS NULL OR updated_ms >= ?2))",
        params![profile, since_ms],
    )?;
    let removed = tx.execute(
        "DELETE FROM assist_sessions WHERE profile_id = ?1 AND (?2 IS NULL OR updated_ms >= ?2)",
        params![profile, since_ms],
    )?;
    tx.commit()?;
    Ok(removed)
}

/// Every chat id in the store, at most [`MAX_ALL_IDS`], for the sandbox sweep
/// that removes scratch folders of deleted chats.
pub fn all_ids(conn: &Connection) -> CacheResult<Vec<String>> {
    let mut statement = conn
        .prepare_cached("SELECT DISTINCT chat_id FROM assist_sessions ORDER BY chat_id LIMIT ?1")?;
    let ids = statement
        .query_map(params![MAX_ALL_IDS], |row| row.get(0))?
        .collect::<CacheResult<Vec<String>>>()?;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork_migrations::FORK_META;
    use crate::migrations::apply;

    fn store() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        conn
    }

    fn bodies(count: usize) -> Vec<String> {
        (0..count)
            .map(|index| format!("{{\"m\":{index}}}"))
            .collect()
    }

    fn save(
        conn: &Connection,
        profile: &str,
        chat: &str,
        from: u32,
        items: &[String],
    ) -> SaveOutcome {
        let labels = Labels {
            space: "space",
            title: "title",
        };
        save_messages(conn, profile, chat, labels, 1_000, from, items).unwrap()
    }

    #[test]
    fn save_appends_and_rewrites_the_last_messages() {
        let conn = store();
        assert_eq!(save(&conn, "p1", "c1", 0, &bodies(4)), SaveOutcome::Saved);
        assert_eq!(save(&conn, "p1", "c1", 4, &bodies(1)), SaveOutcome::Saved);
        let rewritten = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(save(&conn, "p1", "c1", 3, &rewritten), SaveOutcome::Saved);
        let loaded = load(&conn, "p1", "c1").unwrap().unwrap();
        assert_eq!(loaded.first_idx, 0);
        assert_eq!(loaded.row.message_count, 5);
        assert_eq!(loaded.messages[3..], ["a".to_owned(), "b".to_owned()]);
        assert_eq!(loaded.messages[0], "{\"m\":0}");
    }

    #[test]
    fn saving_the_stored_messages_again_keeps_the_chat_time() {
        let conn = store();
        let at = |now_ms: i64, from: u32, items: &[String], title: &str| {
            let labels = Labels {
                space: "space",
                title,
            };
            save_messages(&conn, "p1", "c1", labels, now_ms, from, items).unwrap()
        };
        let time = || load(&conn, "p1", "c1").unwrap().unwrap().row.updated_ms;
        assert_eq!(at(1_000, 0, &bodies(4), "title"), SaveOutcome::Saved);

        // Opening the chat writes its last two messages back unchanged (T-803).
        assert_eq!(at(9_000, 2, &bodies(4)[2..], "title"), SaveOutcome::Saved);
        assert_eq!(time(), 1_000);
        // A new title alone is stored without moving the time.
        assert_eq!(at(9_500, 2, &bodies(4)[2..], "renamed"), SaveOutcome::Saved);
        assert_eq!(time(), 1_000);
        assert_eq!(
            load(&conn, "p1", "c1").unwrap().unwrap().row.title,
            "renamed"
        );

        // A changed reply, or one message more, is a change.
        let changed = vec!["{\"m\":2}".to_owned(), "{\"m\":\"edited\"}".to_owned()];
        assert_eq!(at(10_000, 2, &changed, "renamed"), SaveOutcome::Saved);
        assert_eq!(time(), 10_000);
        assert_eq!(at(11_000, 4, &bodies(1), "renamed"), SaveOutcome::Saved);
        assert_eq!(time(), 11_000);
        assert_eq!(
            load(&conn, "p1", "c1").unwrap().unwrap().row.message_count,
            5
        );
    }

    #[test]
    fn load_returns_the_newest_two_thousand_with_their_first_index() {
        let conn = store();
        assert_eq!(
            save(&conn, "p1", "c1", 0, &bodies(2_050)),
            SaveOutcome::Saved
        );
        let loaded = load(&conn, "p1", "c1").unwrap().unwrap();
        assert_eq!(loaded.first_idx, 50);
        assert_eq!(loaded.messages.len(), 2_000);
        assert_eq!(loaded.messages[0], "{\"m\":50}");
    }

    #[test]
    fn profiles_stay_separate_and_may_share_a_chat_id() {
        let conn = store();
        save(&conn, "p1", "c1", 0, &bodies(2));
        save(&conn, "p2", "c1", 0, &bodies(1));
        assert_eq!(
            load(&conn, "p1", "c1").unwrap().unwrap().row.message_count,
            2
        );
        assert_eq!(
            load(&conn, "p2", "c1").unwrap().unwrap().row.message_count,
            1
        );
        assert!(list_history(&conn, "p2", 10).unwrap().len() == 1);
    }

    #[test]
    fn the_twenty_fifth_open_tab_is_refused_and_closing_renumbers() {
        let conn = store();
        for index in 0..25 {
            save(&conn, "p1", &format!("c{index}"), 0, &bodies(1));
        }
        for index in 0..24 {
            assert!(set_tab(&conn, "p1", &format!("c{index}"), true).unwrap());
        }
        assert!(!set_tab(&conn, "p1", "c24", true).unwrap());
        assert_eq!(list_open(&conn, "p1").unwrap().len(), 24);

        assert!(set_tab(&conn, "p1", "c0", false).unwrap());
        let open = list_open(&conn, "p1").unwrap();
        assert_eq!(open.len(), 23);
        assert_eq!(open[0].chat_id, "c1");
        assert_eq!(open[0].tab_pos, Some(0));
        assert_eq!(open[22].tab_pos, Some(22));
        assert!(set_tab(&conn, "p1", "c24", true).unwrap());
        assert_eq!(
            load(&conn, "p1", "c24").unwrap().unwrap().row.tab_pos,
            Some(23)
        );
        assert!(move_tab(&conn, "p1", "c24", 0).unwrap());
        assert_eq!(list_open(&conn, "p1").unwrap()[0].chat_id, "c24");
        assert!(!move_tab(&conn, "p1", "c24", 24).unwrap());
    }

    #[test]
    fn out_of_bounds_input_is_refused_and_changes_nothing() {
        let conn = store();
        save(&conn, "p1", "c1", 0, &bodies(2));
        let before = load(&conn, "p1", "c1").unwrap().unwrap();

        let huge = vec!["x".repeat(MAX_MESSAGE_BYTES + 1)];
        assert_eq!(save(&conn, "p1", "c1", 2, &huge), SaveOutcome::Refused);
        assert_eq!(
            save(&conn, "p1", "a/b", 0, &bodies(1)),
            SaveOutcome::Refused
        );
        assert_eq!(save(&conn, "p1", "c1", 9, &bodies(1)), SaveOutcome::Refused);
        assert!(!set_permission_mode(&conn, "p1", "c1", "always").unwrap());
        let long_summary = "s".repeat(MAX_SUMMARY_BYTES + 1);
        assert!(!save_checkpoint(&conn, "p1", "c1", 1, &long_summary, 1, 1).unwrap());
        assert!(!save_checkpoint(&conn, "p1", "c1", 3, "ok", 1, 1).unwrap());

        assert_eq!(load(&conn, "p1", "c1").unwrap().unwrap(), before);
    }

    #[test]
    fn a_rewrite_before_the_latest_checkpoint_is_refused() {
        let conn = store();
        save(&conn, "p1", "c1", 0, &bodies(4));
        assert!(save_checkpoint(&conn, "p1", "c1", 2, "summary", 9, 1).unwrap());
        assert_eq!(save(&conn, "p1", "c1", 1, &bodies(1)), SaveOutcome::Refused);
        assert_eq!(save(&conn, "p1", "c1", 2, &bodies(1)), SaveOutcome::Saved);
    }

    #[test]
    fn a_full_session_bound_refuses_without_partial_writes_or_eviction() {
        let conn = store();
        for index in 0..MAX_SESSIONS_PER_PROFILE {
            conn.execute(
                "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms)
                 VALUES ('p1', ?1, 1, ?2)",
                params![format!("s{index}"), index],
            )
            .unwrap();
        }
        assert_eq!(save(&conn, "p1", "new", 0, &bodies(2)), SaveOutcome::Full);
        assert!(load(&conn, "p1", "new").unwrap().is_none());
        let kept: i64 = conn
            .query_row("SELECT count(*) FROM assist_sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, MAX_SESSIONS_PER_PROFILE);
    }

    #[test]
    fn a_full_message_bound_refuses_without_partial_writes() {
        let conn = store();
        save(&conn, "p1", "c1", 0, &bodies(1));
        conn.execute(
            "UPDATE assist_sessions SET message_count = 199999 WHERE chat_id = 'c1'",
            [],
        )
        .unwrap();
        assert_eq!(
            save(&conn, "p1", "c1", 199_999, &bodies(2)),
            SaveOutcome::Full
        );
        assert_eq!(
            load(&conn, "p1", "c1").unwrap().unwrap().row.message_count,
            199_999
        );
    }

    #[test]
    fn delete_session_removes_messages_checkpoints_and_its_meta_row() {
        let conn = store();
        save(&conn, "p1", "c1", 0, &bodies(3));
        assert!(save_checkpoint(&conn, "p1", "c1", 2, "summary", 5, 1).unwrap());
        conn.execute(
            "INSERT INTO assist_chat_meta(profile_id, chat_id, title) VALUES ('p1', 'c1', 'Plan')",
            [],
        )
        .unwrap();
        assert!(delete_session(&conn, "p1", "c1").unwrap());
        assert!(load(&conn, "p1", "c1").unwrap().is_none());
        let leftovers: i64 = conn
            .query_row(
                "SELECT (SELECT count(*) FROM assist_messages)
                    + (SELECT count(*) FROM assist_compactions)
                    + (SELECT count(*) FROM assist_chat_meta)",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(leftovers, 0);
        assert!(!delete_session(&conn, "p1", "c1").unwrap());
    }

    #[test]
    fn delete_profile_and_clear_since_remove_only_what_they_should() {
        let conn = store();
        conn.execute_batch(
            "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms)
             VALUES ('p1', 'old', 1, 100), ('p1', 'new', 1, 900), ('p2', 'other', 1, 100);",
        )
        .unwrap();
        assert_eq!(clear_since(&conn, "p1", Some(500)).unwrap(), 1);
        assert!(load(&conn, "p1", "new").unwrap().is_none());
        assert!(load(&conn, "p1", "old").unwrap().is_some());
        assert!(load(&conn, "p2", "other").unwrap().is_some());

        assert_eq!(delete_profile(&conn, "p1").unwrap(), 1);
        assert!(load(&conn, "p1", "old").unwrap().is_none());
        assert!(load(&conn, "p2", "other").unwrap().is_some());

        assert_eq!(clear_since(&conn, "p2", None).unwrap(), 1);
        assert!(all_ids(&conn).unwrap().is_empty());
    }

    #[test]
    fn list_history_is_newest_first_and_capped() {
        let conn = store();
        conn.execute_batch(
            "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms)
             VALUES ('p1', 'a', 1, 10), ('p1', 'b', 1, 30), ('p1', 'c', 1, 20);",
        )
        .unwrap();
        let ids: Vec<String> = list_history(&conn, "p1", 2)
            .unwrap()
            .into_iter()
            .map(|row| row.chat_id)
            .collect();
        assert_eq!(ids, ["b".to_owned(), "c".to_owned()]);
    }

    #[test]
    fn the_store_survives_a_reopen_through_the_actor() {
        let dir = tempfile::tempdir().unwrap();
        {
            let store = crate::actor::SqliteStore::open(dir.path()).unwrap();
            let saved = store.with_assist_meta(|conn| {
                save(conn, "p1", "c1", 0, &bodies(2)) == SaveOutcome::Saved
                    && set_tab(conn, "p1", "c1", true).unwrap()
            });
            assert_eq!(saved, Some(true));
        }
        let store = crate::actor::SqliteStore::open(dir.path()).unwrap();
        let loaded = store
            .with_assist_meta(|conn| load(conn, "p1", "c1").unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(loaded.messages.len(), 2);
        assert_eq!(loaded.row.tab_pos, Some(0));
    }

    #[test]
    fn cli_session_id_round_trips_excludes_mail_and_private_and_cleans_on_delete() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::actor::SqliteStore::open(dir.path()).unwrap();
        store
            .with_assist_meta(|conn| {
                // Normal chat stores and reads back
                assert!(
                    set_cli_session_id(conn, "p1", "c1", "sess-abc-123", false, false).unwrap()
                );
                assert_eq!(
                    cli_session_id(conn, "p1", "c1").unwrap().as_deref(),
                    Some("sess-abc-123")
                );

                // Mail-tainted and private-window chats are excluded
                assert!(!set_cli_session_id(conn, "p1", "c-mail", "sess-m", true, false).unwrap());
                assert_eq!(cli_session_id(conn, "p1", "c-mail").unwrap(), None);

                assert!(!set_cli_session_id(conn, "p1", "c-priv", "sess-p", false, true).unwrap());
                assert_eq!(cli_session_id(conn, "p1", "c-priv").unwrap(), None);

                // Bounds check (> 128 chars or non-ASCII / control)
                let too_long = "a".repeat(MAX_CLI_SESSION_ID_BYTES + 1);
                assert!(!set_cli_session_id(conn, "p1", "c1", &too_long, false, false).unwrap());
                assert!(!set_cli_session_id(conn, "p1", "c1", "bad id", false, false).unwrap());

                // Delete conversation removes both session and cli_session_id
                assert_eq!(save(conn, "p1", "c1", 0, &bodies(1)), SaveOutcome::Saved);
                assert!(delete_session(conn, "p1", "c1").unwrap());
                assert_eq!(cli_session_id(conn, "p1", "c1").unwrap(), None);
            })
            .unwrap();
    }
}
