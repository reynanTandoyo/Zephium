//! The store the Ask service saves chats through. The service knows nothing of
//! SQLite: it saves and reads messages as opaque JSON strings through this
//! port. The desktop backs it with the fork database; tests use the in-memory
//! `MemorySessions`; a service with no store attached uses `NoSessions`.

use zephium_core::ids::ProfileId;

/// Most messages one load returns: the newest ones of the chat.
pub const MAX_LOAD_MESSAGES: usize = 2_000;

/// One chat as listed, without its messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionRow {
    /// The chat id (letters, digits and `-`).
    pub id: String,
    /// The Space the chat was last used in.
    pub space: String,
    /// The chat title (no control characters).
    pub title: String,
    /// When the chat was created, in milliseconds since the Unix epoch.
    pub created_ms: u64,
    /// When the chat last changed, in milliseconds since the Unix epoch.
    pub updated_ms: u64,
    /// Position in the open-tab strip; `None` when the tab is closed.
    pub tab_pos: Option<u16>,
    /// `always_ask` or `always_allow`; `None` when no mode was stored.
    pub permission_mode: Option<String>,
    /// How many messages the chat stores.
    pub message_count: u32,
}

/// The latest compaction checkpoint of a chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionCheckpoint {
    /// The number of messages, counted from the start of the chat, that the
    /// summary replaces.
    pub up_to: u32,
    /// The summary text (at most 16 KiB).
    pub summary: String,
    /// Tokens the summary stands for.
    pub tokens: u32,
}

/// A chat opened from the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedSession {
    /// The chat's row.
    pub row: SessionRow,
    /// The index, within the whole chat, of the first message in `messages`.
    pub first_idx: u32,
    /// The newest messages (at most [`MAX_LOAD_MESSAGES`]), as stored JSON, in order.
    pub messages: Vec<String>,
    /// The latest checkpoint, if the chat has one.
    pub checkpoint: Option<SessionCheckpoint>,
}

/// The outcome of saving messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveResult {
    /// The messages are stored.
    Saved,
    /// Refused because the input is out of bounds or starts past the stored
    /// count. Nothing changed.
    Refused,
    /// Refused because a per-profile bound is full. Nothing changed and nothing
    /// was evicted.
    Full,
}

/// The chat store the service needs. Every method either does what it says or
/// changes nothing: a `false` or a `Refused` leaves the store as it was.
pub trait SessionStore: Send + Sync {
    /// The chats with an open tab, in tab order.
    fn list_open(&self, profile: &ProfileId) -> Vec<SessionRow>;

    /// The newest `limit` chats of the profile, newest first.
    fn list_history(&self, profile: &ProfileId, limit: u32) -> Vec<SessionRow>;

    /// One chat, with its newest messages and its latest checkpoint; `None`
    /// when the chat does not exist.
    fn load(&self, profile: &ProfileId, id: &str) -> Option<LoadedSession>;

    /// Stores `messages` from index `from_idx` on, replacing whatever was stored
    /// from that index, and sets the chat's space and title. Creates the chat
    /// when it is missing.
    fn save(
        &self,
        profile: &ProfileId,
        id: &str,
        space: &str,
        title: &str,
        from_idx: u32,
        messages: &[String],
    ) -> SaveResult;

    /// Stores a checkpoint whose `up_to` is within the stored messages and past
    /// the latest checkpoint's.
    fn save_checkpoint(
        &self,
        profile: &ProfileId,
        id: &str,
        checkpoint: &SessionCheckpoint,
    ) -> bool;

    /// Opens (`open` true) or closes the chat's tab. Opening an open tab keeps
    /// its place; a full strip refuses; closing renumbers the others.
    fn set_tab(&self, profile: &ProfileId, id: &str, open: bool) -> bool;

    /// Stores the chat's permission mode (`always_ask` or `always_allow`).
    fn set_permission(&self, profile: &ProfileId, id: &str, mode: &str) -> bool;

    /// Deletes the chat with its messages and checkpoints.
    fn delete(&self, profile: &ProfileId, id: &str) -> bool;
}

/// The store of a service with none attached: every read is empty and every
/// write is refused.
pub struct NoSessions;

impl SessionStore for NoSessions {
    fn list_open(&self, _profile: &ProfileId) -> Vec<SessionRow> {
        Vec::new()
    }

    fn list_history(&self, _profile: &ProfileId, _limit: u32) -> Vec<SessionRow> {
        Vec::new()
    }

    fn load(&self, _profile: &ProfileId, _id: &str) -> Option<LoadedSession> {
        None
    }

    fn save(
        &self,
        _profile: &ProfileId,
        _id: &str,
        _space: &str,
        _title: &str,
        _from_idx: u32,
        _messages: &[String],
    ) -> SaveResult {
        SaveResult::Refused
    }

    fn save_checkpoint(
        &self,
        _profile: &ProfileId,
        _id: &str,
        _checkpoint: &SessionCheckpoint,
    ) -> bool {
        false
    }

    fn set_tab(&self, _profile: &ProfileId, _id: &str, _open: bool) -> bool {
        false
    }

    fn set_permission(&self, _profile: &ProfileId, _id: &str, _mode: &str) -> bool {
        false
    }

    fn delete(&self, _profile: &ProfileId, _id: &str) -> bool {
        false
    }
}

#[cfg(test)]
pub(crate) use memory::MemorySessions;

#[cfg(test)]
mod memory {
    //! An in-memory `SessionStore` with the same rules as the fork database
    //! functions: the open-tab limit, refusals past the stored count, and a
    //! delete that removes everything of the chat.

    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, PoisonError};

    use zephium_core::ids::ProfileId;

    use super::{
        LoadedSession, SaveResult, SessionCheckpoint, SessionRow, SessionStore, MAX_LOAD_MESSAGES,
    };

    /// Most chats one profile may keep open as tabs.
    const MAX_OPEN_TABS: usize = 24;
    /// Most chats one profile may store.
    const MAX_SESSIONS: usize = 10_000;
    /// Most messages one chat may store.
    const MAX_MESSAGES: usize = 200_000;
    /// Largest message, in bytes.
    const MAX_MESSAGE_BYTES: usize = 1_048_576;
    /// Largest checkpoint summary, in bytes.
    const MAX_SUMMARY_BYTES: usize = 16_384;

    #[derive(Clone, Default)]
    struct Chat {
        row: SessionRow,
        messages: Vec<String>,
        checkpoint: Option<SessionCheckpoint>,
    }

    /// Chats keyed by profile and chat id.
    #[derive(Default)]
    pub(crate) struct MemorySessions {
        chats: Mutex<BTreeMap<(ProfileId, String), Chat>>,
        clock: AtomicU64,
    }

    fn key(profile: &ProfileId, id: &str) -> (ProfileId, String) {
        (*profile, id.to_owned())
    }

    impl MemorySessions {
        fn now(&self) -> u64 {
            self.clock.fetch_add(1, Ordering::Relaxed) + 1
        }

        fn chats(&self) -> std::sync::MutexGuard<'_, BTreeMap<(ProfileId, String), Chat>> {
            self.chats.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    impl SessionStore for MemorySessions {
        fn list_open(&self, profile: &ProfileId) -> Vec<SessionRow> {
            let chats = self.chats();
            let mut rows: Vec<SessionRow> = chats
                .iter()
                .filter(|((owner, _), chat)| *owner == *profile && chat.row.tab_pos.is_some())
                .map(|(_, chat)| chat.row.clone())
                .collect();
            rows.sort_by_key(|row| row.tab_pos);
            rows
        }

        fn list_history(&self, profile: &ProfileId, limit: u32) -> Vec<SessionRow> {
            let chats = self.chats();
            let mut rows: Vec<SessionRow> = chats
                .iter()
                .filter(|((owner, _), _)| *owner == *profile)
                .map(|(_, chat)| chat.row.clone())
                .collect();
            rows.sort_by_key(|row| std::cmp::Reverse(row.updated_ms));
            rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
            rows
        }

        fn load(&self, profile: &ProfileId, id: &str) -> Option<LoadedSession> {
            let chats = self.chats();
            let chat = chats.get(&key(profile, id))?;
            let total = chat.messages.len();
            let start = total.saturating_sub(MAX_LOAD_MESSAGES);
            Some(LoadedSession {
                row: chat.row.clone(),
                first_idx: u32::try_from(start).unwrap_or(u32::MAX),
                messages: chat.messages[start..].to_vec(),
                checkpoint: chat.checkpoint.clone(),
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
            if title.len() > 200 || space.len() > 128 || title.chars().any(char::is_control) {
                return SaveResult::Refused;
            }
            if messages.iter().any(|body| body.len() > MAX_MESSAGE_BYTES) {
                return SaveResult::Refused;
            }
            let mut chats = self.chats();
            let exists = chats.contains_key(&key(profile, id));
            let from = usize::try_from(from_idx).unwrap_or(usize::MAX);
            let stored = chats
                .get(&key(profile, id))
                .map_or(0, |chat| chat.messages.len());
            if from > stored {
                return SaveResult::Refused;
            }
            let total = from + messages.len();
            if total > MAX_MESSAGES {
                return SaveResult::Full;
            }
            let owned = chats.keys().filter(|(owner, _)| *owner == *profile).count();
            if !exists && owned >= MAX_SESSIONS {
                return SaveResult::Full;
            }
            let now = self.now();
            let chat = chats.entry(key(profile, id)).or_insert_with(|| Chat {
                row: SessionRow {
                    id: id.to_owned(),
                    created_ms: now,
                    ..SessionRow::default()
                },
                ..Chat::default()
            });
            chat.messages.truncate(from);
            chat.messages.extend(messages.iter().cloned());
            chat.row.space = space.to_owned();
            chat.row.title = title.to_owned();
            chat.row.updated_ms = now;
            chat.row.message_count = u32::try_from(chat.messages.len()).unwrap_or(u32::MAX);
            SaveResult::Saved
        }

        fn save_checkpoint(
            &self,
            profile: &ProfileId,
            id: &str,
            checkpoint: &SessionCheckpoint,
        ) -> bool {
            if checkpoint.summary.len() > MAX_SUMMARY_BYTES {
                return false;
            }
            let mut chats = self.chats();
            let Some(chat) = chats.get_mut(&key(profile, id)) else {
                return false;
            };
            let up_to = usize::try_from(checkpoint.up_to).unwrap_or(usize::MAX);
            let latest = chat.checkpoint.as_ref().map(|old| old.up_to);
            if up_to > chat.messages.len() || latest.is_some_and(|old| checkpoint.up_to <= old) {
                return false;
            }
            chat.checkpoint = Some(checkpoint.clone());
            true
        }

        fn set_tab(&self, profile: &ProfileId, id: &str, open: bool) -> bool {
            let mut chats = self.chats();
            let Some(current) = chats.get(&key(profile, id)).map(|chat| chat.row.tab_pos) else {
                return false;
            };
            if open {
                if current.is_some() {
                    return true;
                }
                let open_count = chats
                    .iter()
                    .filter(|((owner, _), chat)| *owner == *profile && chat.row.tab_pos.is_some())
                    .count();
                if open_count >= MAX_OPEN_TABS {
                    return false;
                }
                let position = u16::try_from(open_count).unwrap_or(u16::MAX);
                if let Some(chat) = chats.get_mut(&key(profile, id)) {
                    chat.row.tab_pos = Some(position);
                }
                return true;
            }
            let Some(closed) = current else {
                return true;
            };
            for ((owner, _), chat) in chats.iter_mut() {
                if *owner != *profile {
                    continue;
                }
                if let Some(position) = chat.row.tab_pos.filter(|position| *position > closed) {
                    chat.row.tab_pos = Some(position - 1);
                }
            }
            if let Some(chat) = chats.get_mut(&key(profile, id)) {
                chat.row.tab_pos = None;
            }
            true
        }

        fn set_permission(&self, profile: &ProfileId, id: &str, mode: &str) -> bool {
            if !matches!(mode, "always_ask" | "always_allow") {
                return false;
            }
            let mut chats = self.chats();
            let Some(chat) = chats.get_mut(&key(profile, id)) else {
                return false;
            };
            chat.row.permission_mode = Some(mode.to_owned());
            true
        }

        fn delete(&self, profile: &ProfileId, id: &str) -> bool {
            self.chats().remove(&key(profile, id)).is_some()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> ProfileId {
        ProfileId::from(7)
    }

    fn other_profile() -> ProfileId {
        ProfileId::from(8)
    }

    fn messages(count: usize) -> Vec<String> {
        (0..count)
            .map(|index| format!("{{\"m\":{index}}}"))
            .collect()
    }

    #[test]
    fn memory_store_saves_appends_and_rewrites_the_tail() {
        let store = MemorySessions::default();
        let save = |from, bodies: &[String]| store.save(&profile(), "c1", "s", "t", from, bodies);
        assert_eq!(save(0, &messages(3)), SaveResult::Saved);
        assert_eq!(save(3, &messages(1)), SaveResult::Saved);
        let rewritten = vec!["last".to_owned()];
        assert_eq!(save(3, &rewritten), SaveResult::Saved);
        let loaded = store.load(&profile(), "c1").unwrap();
        assert_eq!(loaded.first_idx, 0);
        assert_eq!(loaded.row.message_count, 4);
        assert_eq!(loaded.messages[3], "last");
        assert_eq!(save(9, &messages(1)), SaveResult::Refused);
        assert_eq!(store.load(&profile(), "c1").unwrap().messages.len(), 4);
    }

    #[test]
    fn load_returns_only_the_newest_messages_with_their_first_index() {
        let store = MemorySessions::default();
        assert_eq!(
            store.save(&profile(), "c1", "s", "t", 0, &messages(2_050)),
            SaveResult::Saved
        );
        let loaded = store.load(&profile(), "c1").unwrap();
        assert_eq!(loaded.first_idx, 50);
        assert_eq!(loaded.messages.len(), MAX_LOAD_MESSAGES);
    }

    #[test]
    fn the_open_tab_strip_holds_twenty_four_and_closing_renumbers() {
        let store = MemorySessions::default();
        for index in 0..25 {
            let id = format!("c{index}");
            assert_eq!(
                store.save(&profile(), &id, "s", "t", 0, &messages(1)),
                SaveResult::Saved
            );
        }
        for index in 0..24 {
            assert!(store.set_tab(&profile(), &format!("c{index}"), true));
        }
        assert!(!store.set_tab(&profile(), "c24", true));
        assert_eq!(store.list_open(&profile()).len(), 24);

        assert!(store.set_tab(&profile(), "c0", false));
        let open = store.list_open(&profile());
        assert_eq!(open.len(), 23);
        assert_eq!(open[0].id, "c1");
        assert_eq!(open[0].tab_pos, Some(0));
        assert_eq!(open[22].tab_pos, Some(22));
        assert!(store.set_tab(&profile(), "c24", true));
        assert_eq!(store.load(&profile(), "c24").unwrap().row.tab_pos, Some(23));
    }

    #[test]
    fn checkpoints_must_fit_the_stored_messages_and_move_forward() {
        let store = MemorySessions::default();
        store.save(&profile(), "c1", "s", "t", 0, &messages(4));
        let checkpoint = |up_to| SessionCheckpoint {
            up_to,
            summary: "summary".into(),
            tokens: 10,
        };
        assert!(!store.save_checkpoint(&profile(), "c1", &checkpoint(5)));
        assert!(store.save_checkpoint(&profile(), "c1", &checkpoint(4)));
        assert!(!store.save_checkpoint(&profile(), "c1", &checkpoint(4)));
        assert_eq!(
            store
                .load(&profile(), "c1")
                .unwrap()
                .checkpoint
                .unwrap()
                .up_to,
            4
        );
    }

    #[test]
    fn permission_modes_are_only_the_two_known_ones() {
        let store = MemorySessions::default();
        store.save(&profile(), "c1", "s", "t", 0, &messages(1));
        assert!(store.set_permission(&profile(), "c1", "always_allow"));
        assert!(!store.set_permission(&profile(), "c1", "ALWAYS_ALLOW"));
        assert!(!store.set_permission(&profile(), "missing", "always_ask"));
        assert_eq!(
            store
                .load(&profile(), "c1")
                .unwrap()
                .row
                .permission_mode
                .as_deref(),
            Some("always_allow")
        );
    }

    #[test]
    fn delete_removes_the_chat_and_nothing_of_another_profile() {
        let store = MemorySessions::default();
        store.save(&profile(), "c1", "s", "t", 0, &messages(2));
        store.save(&other_profile(), "c1", "s", "t", 0, &messages(1));
        assert!(store.set_tab(&profile(), "c1", true));
        assert!(store.delete(&profile(), "c1"));
        assert!(store.load(&profile(), "c1").is_none());
        assert!(store.list_open(&profile()).is_empty());
        assert!(store.list_history(&profile(), 10).is_empty());
        assert!(!store.delete(&profile(), "c1"));
        assert!(store.load(&other_profile(), "c1").is_some());
    }

    #[test]
    fn a_refused_save_changes_nothing() {
        let store = MemorySessions::default();
        let too_big = vec!["x".repeat(1_048_576 + 1)];
        assert_eq!(
            store.save(&profile(), "c1", "s", "t", 0, &too_big),
            SaveResult::Refused
        );
        assert!(store.load(&profile(), "c1").is_none());
    }

    #[test]
    fn no_sessions_reads_nothing_and_refuses_every_write() {
        let store = NoSessions;
        assert!(store.list_open(&profile()).is_empty());
        assert!(store.list_history(&profile(), 10).is_empty());
        assert!(store.load(&profile(), "c1").is_none());
        assert_eq!(
            store.save(&profile(), "c1", "s", "t", 0, &messages(1)),
            SaveResult::Refused
        );
        assert!(!store.set_tab(&profile(), "c1", true));
        assert!(!store.set_permission(&profile(), "c1", "always_ask"));
        assert!(!store.delete(&profile(), "c1"));
    }
}
