//! Fork-owned (T-436): the labels of a saved Ask Zephium conversation that the
//! upstream `chats` table does not hold: the AI app and model that answered, a
//! pin and a custom title. They live in `assist_chat_meta` in `fork.sqlite`
//! (`FORK_META` v6), keyed by profile and chat id. The archived flag (T-792)
//! joined them in `FORK_META` v13.
//!
//! Plain functions on a `Connection`, like the mail cache: every input is
//! bounded here, a refused input returns `false` or an empty answer and changes
//! nothing. No conversation text and no secret is stored.

use rusqlite::{params, Connection};

use crate::mail_cache::CacheResult;

/// Longest app or model label, in bytes.
pub const MAX_META_LABEL_BYTES: usize = 64;
/// Longest custom title, in bytes.
pub const MAX_META_TITLE_BYTES: usize = 200;
/// Longest profile id, in bytes.
pub const MAX_META_PROFILE_BYTES: usize = 64;
/// Longest chat id, in bytes (the `chats` table's own limit).
pub const MAX_META_CHAT_ID_BYTES: usize = 40;
/// Ids one query or prune may name.
pub const MAX_META_IDS: usize = 200;

/// What is kept for one conversation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssistChatMeta {
    /// The conversation.
    pub chat_id: String,
    /// The AI app that answered, such as `claude_code`; empty when unknown.
    pub app: String,
    /// The model that answered; empty when unknown.
    pub model: String,
    /// Pinned to the top of the history.
    pub pinned: bool,
    /// The person's own title; empty keeps the title made from the first message.
    pub title: String,
    /// Archived (T-792): out of the history lists and the open chat tabs,
    /// listed under Archived until it is unarchived or deleted.
    pub archived: bool,
}

fn valid_profile(profile: &str) -> bool {
    (1..=MAX_META_PROFILE_BYTES).contains(&profile.len())
}

fn valid_chat(chat: &str) -> bool {
    (1..=MAX_META_CHAT_ID_BYTES).contains(&chat.len())
        && chat
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn clean_label(value: &str, limit: usize) -> bool {
    value.len() <= limit && !value.chars().any(char::is_control)
}

/// Records the app and model that answered; the pin and title stay as they
/// were. False when an input is out of bounds.
pub fn upsert_meta(
    conn: &Connection,
    profile: &str,
    chat: &str,
    app: &str,
    model: &str,
) -> CacheResult<bool> {
    if !valid_profile(profile)
        || !valid_chat(chat)
        || !clean_label(app, MAX_META_LABEL_BYTES)
        || !clean_label(model, MAX_META_LABEL_BYTES)
    {
        return Ok(false);
    }
    conn.prepare_cached(
        "INSERT INTO assist_chat_meta(profile_id, chat_id, app, model)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(profile_id, chat_id) DO UPDATE SET
             app = excluded.app, model = excluded.model",
    )?
    .execute(params![profile, chat, app, model])?;
    Ok(true)
}

/// Pins or unpins a conversation. False when an input is out of bounds.
pub fn set_pinned(conn: &Connection, profile: &str, chat: &str, pinned: bool) -> CacheResult<bool> {
    if !valid_profile(profile) || !valid_chat(chat) {
        return Ok(false);
    }
    conn.prepare_cached(
        "INSERT INTO assist_chat_meta(profile_id, chat_id, pinned) VALUES (?1, ?2, ?3)
         ON CONFLICT(profile_id, chat_id) DO UPDATE SET pinned = excluded.pinned",
    )?
    .execute(params![profile, chat, i64::from(pinned)])?;
    Ok(true)
}

/// Archives or unarchives a conversation (T-792). False when an input is out
/// of bounds.
pub fn set_archived(
    conn: &Connection,
    profile: &str,
    chat: &str,
    archived: bool,
) -> CacheResult<bool> {
    if !valid_profile(profile) || !valid_chat(chat) {
        return Ok(false);
    }
    conn.prepare_cached(
        "INSERT INTO assist_chat_meta(profile_id, chat_id, archived) VALUES (?1, ?2, ?3)
         ON CONFLICT(profile_id, chat_id) DO UPDATE SET archived = excluded.archived",
    )?
    .execute(params![profile, chat, i64::from(archived)])?;
    Ok(true)
}

/// Sets the person's own title (empty clears it). False when an input is out
/// of bounds or the title holds a control character.
pub fn set_title(conn: &Connection, profile: &str, chat: &str, title: &str) -> CacheResult<bool> {
    if !valid_profile(profile) || !valid_chat(chat) || !clean_label(title, MAX_META_TITLE_BYTES) {
        return Ok(false);
    }
    conn.prepare_cached(
        "INSERT INTO assist_chat_meta(profile_id, chat_id, title) VALUES (?1, ?2, ?3)
         ON CONFLICT(profile_id, chat_id) DO UPDATE SET title = excluded.title",
    )?
    .execute(params![profile, chat, title])?;
    Ok(true)
}

/// How many conversations of the profile are pinned.
pub fn pinned_count(conn: &Connection, profile: &str) -> CacheResult<usize> {
    if !valid_profile(profile) {
        return Ok(0);
    }
    conn.prepare_cached(
        "SELECT count(*) FROM assist_chat_meta WHERE profile_id = ?1 AND pinned = 1",
    )?
    .query_row([profile], |row| row.get::<_, i64>(0))
    .map(|count| count as usize)
}

/// The labels of the named conversations, in the order asked; a conversation
/// with none is left out. More than [`MAX_META_IDS`] ids, or an invalid one,
/// answers nothing.
pub fn meta_for(
    conn: &Connection,
    profile: &str,
    ids: &[String],
) -> CacheResult<Vec<AssistChatMeta>> {
    if !valid_profile(profile) || ids.len() > MAX_META_IDS || ids.iter().any(|id| !valid_chat(id)) {
        return Ok(Vec::new());
    }
    let mut query = conn.prepare_cached(
        "SELECT app, model, pinned, title, archived FROM assist_chat_meta
         WHERE profile_id = ?1 AND chat_id = ?2",
    )?;
    let mut found = Vec::with_capacity(ids.len());
    for id in ids {
        let row = query.query_row(params![profile, id], |row| {
            Ok(AssistChatMeta {
                chat_id: id.clone(),
                app: row.get(0)?,
                model: row.get(1)?,
                pinned: row.get::<_, i64>(2)? == 1,
                title: row.get(3)?,
                archived: row.get::<_, i64>(4)? == 1,
            })
        });
        match row {
            Ok(meta) => found.push(meta),
            Err(rusqlite::Error::QueryReturnedNoRows) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(found)
}

/// Removes the labels of one conversation.
pub fn delete_meta(conn: &Connection, profile: &str, chat: &str) -> CacheResult<bool> {
    if !valid_profile(profile) || !valid_chat(chat) {
        return Ok(false);
    }
    let removed = conn
        .prepare_cached("DELETE FROM assist_chat_meta WHERE profile_id = ?1 AND chat_id = ?2")?
        .execute(params![profile, chat])?;
    Ok(removed > 0)
}

/// Removes the profile's labels of every conversation not in `keep` (the ids
/// the `chats` table still holds). A list longer than [`MAX_META_IDS`] or with
/// an invalid id removes nothing. Returns how many rows went.
pub fn prune(conn: &Connection, profile: &str, keep: &[String]) -> CacheResult<usize> {
    if !valid_profile(profile) || keep.len() > MAX_META_IDS || keep.iter().any(|id| !valid_chat(id))
    {
        return Ok(0);
    }
    let held: Vec<String> = conn
        .prepare_cached("SELECT chat_id FROM assist_chat_meta WHERE profile_id = ?1")?
        .query_map([profile], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let mut removed = 0;
    for chat in held.iter().filter(|chat| !keep.contains(chat)) {
        removed += conn
            .prepare_cached("DELETE FROM assist_chat_meta WHERE profile_id = ?1 AND chat_id = ?2")?
            .execute(params![profile, chat])?;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork_migrations::FORK_META;
    use crate::migrations::apply;

    fn store() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn, FORK_META).unwrap();
        conn
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn upsert_and_read_back_in_the_order_asked() {
        let conn = store();
        assert!(upsert_meta(&conn, "p1", "c1", "claude_code", "sonnet").unwrap());
        assert!(upsert_meta(&conn, "p1", "c2", "antigravity", "gemini").unwrap());
        let found = meta_for(&conn, "p1", &ids(&["c2", "c1", "missing"])).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].chat_id, "c2");
        assert_eq!(found[0].app, "antigravity");
        assert_eq!(found[1].model, "sonnet");
        assert!(!found[1].pinned);
        assert_eq!(found[1].title, "");
    }

    #[test]
    fn a_new_answer_updates_the_app_and_keeps_the_pin_and_title() {
        let conn = store();
        upsert_meta(&conn, "p1", "c1", "claude_code", "sonnet").unwrap();
        set_pinned(&conn, "p1", "c1", true).unwrap();
        set_title(&conn, "p1", "c1", "Pricing").unwrap();
        upsert_meta(&conn, "p1", "c1", "antigravity", "gemini").unwrap();
        let meta = &meta_for(&conn, "p1", &ids(&["c1"])).unwrap()[0];
        assert_eq!(
            (meta.app.as_str(), meta.model.as_str()),
            ("antigravity", "gemini")
        );
        assert!(meta.pinned);
        assert_eq!(meta.title, "Pricing");
    }

    #[test]
    fn archive_toggles_and_keeps_the_other_labels() {
        let conn = store();
        upsert_meta(&conn, "p1", "c1", "claude_code", "sonnet").unwrap();
        set_pinned(&conn, "p1", "c1", true).unwrap();
        set_title(&conn, "p1", "c1", "Pricing").unwrap();
        assert!(!meta_for(&conn, "p1", &ids(&["c1"])).unwrap()[0].archived);
        assert!(set_archived(&conn, "p1", "c1", true).unwrap());
        let meta = &meta_for(&conn, "p1", &ids(&["c1"])).unwrap()[0];
        assert!(meta.archived);
        assert!(meta.pinned);
        assert_eq!(meta.title, "Pricing");
        assert_eq!(meta.app, "claude_code");
        // A new answer records the app and keeps the archive flag.
        upsert_meta(&conn, "p1", "c1", "antigravity", "gemini").unwrap();
        assert!(meta_for(&conn, "p1", &ids(&["c1"])).unwrap()[0].archived);
        assert!(set_archived(&conn, "p1", "c1", false).unwrap());
        assert!(!meta_for(&conn, "p1", &ids(&["c1"])).unwrap()[0].archived);
        // A chat with no labels yet gets a row of its own.
        assert!(set_archived(&conn, "p1", "c2", true).unwrap());
        assert!(meta_for(&conn, "p1", &ids(&["c2"])).unwrap()[0].archived);
        // Another profile's chat of the same id stays as it was.
        upsert_meta(&conn, "p2", "c2", "a", "m").unwrap();
        assert!(!meta_for(&conn, "p2", &ids(&["c2"])).unwrap()[0].archived);
    }

    #[test]
    fn archive_refuses_out_of_bounds_input_and_changes_nothing() {
        let conn = store();
        assert!(!set_archived(&conn, "", "c1", true).unwrap());
        assert!(!set_archived(&conn, &"p".repeat(65), "c1", true).unwrap());
        assert!(!set_archived(&conn, "p1", "", true).unwrap());
        assert!(!set_archived(&conn, "p1", "bad id", true).unwrap());
        assert!(!set_archived(&conn, "p1", &"c".repeat(41), true).unwrap());
        let count: i64 = conn
            .query_row("SELECT count(*) FROM assist_chat_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
        // The column itself refuses anything but 0 and 1.
        assert!(conn
            .execute(
                "INSERT INTO assist_chat_meta(profile_id, chat_id, archived) VALUES ('p1', 'c1', 2)",
                [],
            )
            .is_err());
    }

    #[test]
    fn the_migration_from_version_twelve_keeps_labels_and_starts_unarchived() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn, &FORK_META[..12]).unwrap();
        conn.execute(
            "INSERT INTO assist_chat_meta(profile_id, chat_id, app, model, pinned, title)
             VALUES ('p1', 'c1', 'claude_code', 'sonnet', 1, 'Plan')",
            [],
        )
        .unwrap();
        apply(&mut conn, FORK_META).unwrap();
        let meta = &meta_for(&conn, "p1", &ids(&["c1"])).unwrap()[0];
        assert_eq!(meta.title, "Plan");
        assert!(meta.pinned);
        assert!(!meta.archived);
        assert!(set_archived(&conn, "p1", "c1", true).unwrap());
    }

    #[test]
    fn pin_toggles_and_counts() {
        let conn = store();
        assert_eq!(pinned_count(&conn, "p1").unwrap(), 0);
        set_pinned(&conn, "p1", "c1", true).unwrap();
        set_pinned(&conn, "p1", "c2", true).unwrap();
        assert_eq!(pinned_count(&conn, "p1").unwrap(), 2);
        set_pinned(&conn, "p1", "c1", false).unwrap();
        assert_eq!(pinned_count(&conn, "p1").unwrap(), 1);
        assert_eq!(pinned_count(&conn, "other").unwrap(), 0);
    }

    #[test]
    fn out_of_bounds_input_is_refused_and_changes_nothing() {
        let conn = store();
        let long_title = "t".repeat(201);
        assert!(!set_title(&conn, "p1", "c1", &long_title).unwrap());
        assert!(set_title(&conn, "p1", "c1", &"t".repeat(200)).unwrap());
        assert!(!set_title(&conn, "p1", "c1", "line\nbreak").unwrap());
        assert!(!upsert_meta(&conn, "p1", "", "a", "m").unwrap());
        assert!(!upsert_meta(&conn, "p1", "bad id", "a", "m").unwrap());
        assert!(!upsert_meta(&conn, "p1", &"c".repeat(41), "a", "m").unwrap());
        assert!(!upsert_meta(&conn, "p1", "c9", &"a".repeat(65), "m").unwrap());
        assert!(!upsert_meta(&conn, "", "c9", "a", "m").unwrap());
        assert!(!set_pinned(&conn, &"p".repeat(65), "c9", true).unwrap());
        assert!(!delete_meta(&conn, "p1", "").unwrap());
        let count: i64 = conn
            .query_row("SELECT count(*) FROM assist_chat_meta", [], |r| r.get(0))
            .unwrap();
        // Only the one accepted 200-byte title row exists.
        assert_eq!(count, 1);
    }

    #[test]
    fn too_many_ids_answer_nothing() {
        let conn = store();
        upsert_meta(&conn, "p1", "c1", "a", "m").unwrap();
        let many: Vec<String> = (0..500).map(|n| format!("c{n}")).collect();
        assert!(meta_for(&conn, "p1", &many).unwrap().is_empty());
        assert_eq!(prune(&conn, "p1", &many).unwrap(), 0);
        assert_eq!(meta_for(&conn, "p1", &ids(&["c1"])).unwrap().len(), 1);
        assert!(meta_for(&conn, "p1", &ids(&["bad id"])).unwrap().is_empty());
    }

    #[test]
    fn prune_drops_orphans_of_one_profile_only() {
        let conn = store();
        for chat in ["c1", "c2", "c3"] {
            upsert_meta(&conn, "p1", chat, "a", "m").unwrap();
            upsert_meta(&conn, "p2", chat, "a", "m").unwrap();
        }
        assert_eq!(prune(&conn, "p1", &ids(&["c2"])).unwrap(), 2);
        assert_eq!(
            meta_for(&conn, "p1", &ids(&["c1", "c2", "c3"]))
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            meta_for(&conn, "p2", &ids(&["c1", "c2", "c3"]))
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn delete_removes_one_row() {
        let conn = store();
        upsert_meta(&conn, "p1", "c1", "a", "m").unwrap();
        assert!(delete_meta(&conn, "p1", "c1").unwrap());
        assert!(!delete_meta(&conn, "p1", "c1").unwrap());
        assert!(meta_for(&conn, "p1", &ids(&["c1"])).unwrap().is_empty());
    }

    #[test]
    fn two_profiles_stay_separate() {
        let conn = store();
        upsert_meta(&conn, "p1", "c1", "claude_code", "x").unwrap();
        upsert_meta(&conn, "p2", "c1", "antigravity", "y").unwrap();
        set_pinned(&conn, "p1", "c1", true).unwrap();
        assert!(!meta_for(&conn, "p2", &ids(&["c1"])).unwrap()[0].pinned);
        assert_eq!(
            meta_for(&conn, "p2", &ids(&["c1"])).unwrap()[0].app,
            "antigravity"
        );
    }

    #[test]
    fn the_migration_from_version_five_keeps_existing_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn, &FORK_META[..5]).unwrap();
        conn.execute(
            "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
             imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature,
             save_sent_copy) VALUES ('a', 0, 'n', 'a@b.c', 'h', 993, 'tls', 'h', 465, 'tls', 'u',
             '#000000', '', 1)",
            [],
        )
        .unwrap();
        apply(&mut conn, FORK_META).unwrap();
        let accounts: i64 = conn
            .query_row("SELECT count(*) FROM mail_accounts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(accounts, 1);
        assert!(upsert_meta(&conn, "p1", "c1", "a", "m").unwrap());
    }
}
