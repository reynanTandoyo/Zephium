//! Fork-owned: backs the Ask service's chat store with the fork database
//! (`assist_sessions`, `assist_messages`, `assist_compactions`, `FORK_META` v8)
//! through the store actor. Every method is one bounded job; a store that is
//! busy or recovering answers with the empty or refusing value, never a panic.

use std::sync::{Arc, OnceLock};

use zephium_core::ids::ProfileId;
use zephium_store::assist_sessions as sessions;
use zephium_store::SqliteStore;
use zephium_work_composition::page_assist::session_port::{
    LoadedSession, SaveResult, SessionCheckpoint, SessionRow, SessionStore,
};

/// Called with the chat id after a chat was deleted from the store, so other
/// owners of per-chat data (the Python sandbox's scratch folder) can follow.
static DELETE_HOOK: OnceLock<fn(&str)> = OnceLock::new();

/// Sets the deletion hook. The first one set is kept.
pub(crate) fn set_delete_hook(hook: fn(&str)) {
    let _ = DELETE_HOOK.set(hook);
}

/// The Ask chat store over the fork database.
pub(crate) struct ForkSessions(pub(crate) Arc<SqliteStore>);

impl ForkSessions {
    /// Persists an opaque CLI session id for non-mail, non-private chats.
    #[allow(dead_code)]
    pub(crate) fn set_cli_session_id(
        &self,
        profile: &ProfileId,
        id: &str,
        cli_session_id: &str,
        is_mail: bool,
        is_private: bool,
    ) -> bool {
        let (key, id, cli) = (
            profile.to_string(),
            id.to_owned(),
            cli_session_id.to_owned(),
        );
        self.0
            .with_assist_meta(move |conn| {
                sessions::set_cli_session_id(conn, &key, &id, &cli, is_mail, is_private)
                    .unwrap_or(false)
            })
            .unwrap_or(false)
    }

    /// Reads the stored CLI session id for `(profile, id)`.
    #[allow(dead_code)]
    pub(crate) fn cli_session_id(&self, profile: &ProfileId, id: &str) -> Option<String> {
        let (key, id) = (profile.to_string(), id.to_owned());
        self.0
            .with_assist_meta(move |conn| sessions::cli_session_id(conn, &key, &id).ok().flatten())
            .flatten()
    }

    /// Clears the stored CLI session id and removes any external CLI session file.
    #[allow(dead_code)]
    pub(crate) fn delete_cli_session_id(&self, profile: &ProfileId, id: &str) {
        let (key, id_owned) = (profile.to_string(), id.to_owned());
        let _ = self
            .0
            .with_assist_meta(move |conn| sessions::clear_cli_session_id(conn, &key, &id_owned));
        crate::page_assist::cleanup_cli_session_files(id);
    }
}

fn unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

/// The one place store rows become port rows.
fn port_row(row: sessions::SessionRow) -> SessionRow {
    SessionRow {
        id: row.chat_id,
        space: row.space,
        title: row.title,
        created_ms: u64::try_from(row.created_ms).unwrap_or(0),
        updated_ms: u64::try_from(row.updated_ms).unwrap_or(0),
        tab_pos: row.tab_pos,
        permission_mode: row.permission_mode,
        message_count: row.message_count,
    }
}

impl SessionStore for ForkSessions {
    fn list_open(&self, profile: &ProfileId) -> Vec<SessionRow> {
        let key = profile.to_string();
        self.0
            .with_assist_meta(move |conn| sessions::list_open(conn, &key).unwrap_or_default())
            .unwrap_or_default()
            .into_iter()
            .map(port_row)
            .collect()
    }

    fn list_history(&self, profile: &ProfileId, limit: u32) -> Vec<SessionRow> {
        let key = profile.to_string();
        self.0
            .with_assist_meta(move |conn| {
                sessions::list_history(conn, &key, limit).unwrap_or_default()
            })
            .unwrap_or_default()
            .into_iter()
            .map(port_row)
            .collect()
    }

    fn load(&self, profile: &ProfileId, id: &str) -> Option<LoadedSession> {
        let (key, id) = (profile.to_string(), id.to_owned());
        let loaded = self
            .0
            .with_assist_meta(move |conn| sessions::load(conn, &key, &id).ok().flatten())??;
        Some(LoadedSession {
            row: port_row(loaded.row),
            first_idx: loaded.first_idx,
            messages: loaded.messages,
            checkpoint: loaded.checkpoint.map(|checkpoint| SessionCheckpoint {
                up_to: checkpoint.up_to_idx,
                summary: checkpoint.summary,
                tokens: checkpoint.tokens,
            }),
        })
    }

    fn save(
        &self,
        profile: &ProfileId,
        id: &str,
        space: &str,
        title: &str,
        from_idx: u32,
        messages: &[String],
    ) -> SaveResult {
        let (key, id) = (profile.to_string(), id.to_owned());
        let (space, title) = (space.to_owned(), title.to_owned());
        let bodies = messages.to_vec();
        let outcome = self.0.with_assist_meta(move |conn| {
            sessions::save_messages(
                conn,
                &key,
                &id,
                sessions::Labels {
                    space: &space,
                    title: &title,
                },
                unix_ms(),
                from_idx,
                &bodies,
            )
        });
        match outcome {
            Some(Ok(sessions::SaveOutcome::Saved)) => SaveResult::Saved,
            Some(Ok(sessions::SaveOutcome::Full)) => SaveResult::Full,
            _ => SaveResult::Refused,
        }
    }

    fn save_checkpoint(
        &self,
        profile: &ProfileId,
        id: &str,
        checkpoint: &SessionCheckpoint,
    ) -> bool {
        let (key, id) = (profile.to_string(), id.to_owned());
        let checkpoint = checkpoint.clone();
        self.0
            .with_assist_meta(move |conn| {
                sessions::save_checkpoint(
                    conn,
                    &key,
                    &id,
                    checkpoint.up_to,
                    &checkpoint.summary,
                    checkpoint.tokens,
                    unix_ms(),
                )
                .unwrap_or(false)
            })
            .unwrap_or(false)
    }

    fn set_tab(&self, profile: &ProfileId, id: &str, open: bool) -> bool {
        let (key, id) = (profile.to_string(), id.to_owned());
        self.0
            .with_assist_meta(move |conn| sessions::set_tab(conn, &key, &id, open).unwrap_or(false))
            .unwrap_or(false)
    }

    fn set_permission(&self, profile: &ProfileId, id: &str, mode: &str) -> bool {
        let (key, id, mode) = (profile.to_string(), id.to_owned(), mode.to_owned());
        self.0
            .with_assist_meta(move |conn| {
                sessions::set_permission_mode(conn, &key, &id, &mode).unwrap_or(false)
            })
            .unwrap_or(false)
    }

    fn delete(&self, profile: &ProfileId, id: &str) -> bool {
        let (key, chat) = (profile.to_string(), id.to_owned());
        let deleted = self
            .0
            .with_assist_meta(move |conn| {
                sessions::delete_session(conn, &key, &chat).unwrap_or(false)
            })
            .unwrap_or(false);
        if deleted {
            if let Some(hook) = DELETE_HOOK.get() {
                hook(id);
            }
        }
        deleted
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    static DELETED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn record(id: &str) {
        DELETED.lock().unwrap().push(id.to_owned());
    }

    fn store() -> (tempfile::TempDir, ForkSessions) {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(SqliteStore::open(dir.path()).unwrap());
        (dir, ForkSessions(store))
    }

    fn bodies(count: usize) -> Vec<String> {
        (0..count)
            .map(|index| format!("{{\"m\":{index}}}"))
            .collect()
    }

    #[test]
    fn save_and_load_round_trip_with_a_checkpoint() {
        let (_dir, sessions) = store();
        let profile = ProfileId::from(1);
        assert_eq!(
            sessions.save(&profile, "c1", "space", "Plan", 0, &bodies(4)),
            SaveResult::Saved
        );
        assert!(sessions.save_checkpoint(
            &profile,
            "c1",
            &SessionCheckpoint {
                up_to: 2,
                summary: "so far".into(),
                tokens: 5
            }
        ));
        assert!(sessions.set_permission(&profile, "c1", "always_allow"));
        let loaded = sessions.load(&profile, "c1").unwrap();
        assert_eq!(loaded.row.id, "c1");
        assert_eq!(loaded.row.title, "Plan");
        assert_eq!(loaded.row.message_count, 4);
        assert_eq!(loaded.row.permission_mode.as_deref(), Some("always_allow"));
        assert_eq!(loaded.messages, bodies(4));
        assert_eq!(loaded.checkpoint.unwrap().up_to, 2);
        assert!(sessions.load(&profile, "missing").is_none());
    }

    #[test]
    fn open_tabs_keep_their_order_and_the_twenty_fifth_is_refused() {
        let (_dir, sessions) = store();
        let profile = ProfileId::from(2);
        for index in 0..25 {
            let id = format!("c{index}");
            assert_eq!(
                sessions.save(&profile, &id, "s", "t", 0, &bodies(1)),
                SaveResult::Saved
            );
        }
        assert!(sessions.set_tab(&profile, "c3", true));
        assert!(sessions.set_tab(&profile, "c1", true));
        let open: Vec<String> = sessions
            .list_open(&profile)
            .into_iter()
            .map(|row| row.id)
            .collect();
        assert_eq!(open, ["c3", "c1"]);
        for index in 0..25 {
            let _ = sessions.set_tab(&profile, &format!("c{index}"), true);
        }
        assert_eq!(sessions.list_open(&profile).len(), 24);
        assert!(!sessions.set_tab(&profile, "c24", true));
    }

    #[test]
    fn delete_removes_the_chat_and_calls_the_hook_once_with_the_id() {
        set_delete_hook(record);
        let (_dir, sessions) = store();
        let profile = ProfileId::from(3);
        sessions.save(&profile, "gone-1", "s", "t", 0, &bodies(2));
        assert!(sessions.delete(&profile, "gone-1"));
        assert!(!sessions.delete(&profile, "gone-1"), "already gone");
        assert!(sessions.load(&profile, "gone-1").is_none());
        let calls = DELETED.lock().unwrap();
        assert_eq!(calls.iter().filter(|id| *id == "gone-1").count(), 1);
    }

    #[test]
    fn a_saved_chat_is_listed_in_the_history_and_the_list_is_bounded() {
        let (_dir, sessions) = store();
        let profile = ProfileId::from(7);
        for index in 0..8 {
            let id = format!("chat-{index}");
            assert_eq!(
                sessions.save(
                    &profile,
                    &id,
                    "space",
                    &format!("Chat {index}"),
                    0,
                    &bodies(2)
                ),
                SaveResult::Saved
            );
        }
        // Saved chats are history entries whether or not they are open tabs.
        let all = sessions.list_history(&profile, 1000);
        assert_eq!(all.len(), 8);
        assert!(all.iter().all(|row| row.tab_pos.is_none()));
        assert!(all.iter().all(|row| row.message_count == 2));
        // The caller's limit bounds the list; the store's own cap bounds the caller.
        assert_eq!(sessions.list_history(&profile, 5).len(), 5);
        assert_eq!(sessions.list_history(&profile, 0).len(), 0);
        // A profile that saved nothing has no history.
        assert!(sessions.list_history(&ProfileId::from(8), 1000).is_empty());
    }

    #[test]
    fn two_profiles_stay_separate() {
        let (_dir, sessions) = store();
        let (one, two) = (ProfileId::from(4), ProfileId::from(5));
        sessions.save(&one, "shared", "s", "One", 0, &bodies(1));
        sessions.save(&two, "shared", "s", "Two", 0, &bodies(3));
        assert_eq!(sessions.load(&one, "shared").unwrap().row.title, "One");
        assert_eq!(sessions.load(&two, "shared").unwrap().messages.len(), 3);
        assert!(sessions.delete(&one, "shared"));
        assert!(sessions.load(&two, "shared").is_some());
        assert_eq!(sessions.list_history(&two, 10).len(), 1);
    }

    #[test]
    fn a_message_over_one_mebibyte_is_refused_and_changes_nothing() {
        let (_dir, sessions) = store();
        let profile = ProfileId::from(6);
        let huge = vec!["x".repeat(1_048_576 + 1)];
        assert_eq!(
            sessions.save(&profile, "big", "s", "t", 0, &huge),
            SaveResult::Refused
        );
        assert!(sessions.load(&profile, "big").is_none());
        assert_eq!(
            sessions.save(&profile, "big", "s", "t", 5, &bodies(1)),
            SaveResult::Refused,
            "a start past the stored count is refused too"
        );
    }
}
