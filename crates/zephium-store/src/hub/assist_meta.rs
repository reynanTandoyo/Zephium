//! Fork-owned: gives the actor access to the saved-conversation labels in the
//! fork database (`assist_chat_meta`, `FORK_META` v6).

use super::*;

impl Hub {
    /// Runs `job` over the fork database connection, or returns `None` while
    /// the store is in read-only recovery (the same refusal as the mail cache).
    pub(crate) fn with_assist_meta<R>(
        &mut self,
        job: impl FnOnce(&rusqlite::Connection) -> R,
    ) -> Option<R> {
        if self.recovery_required.is_some() {
            return None;
        }
        Some(job(&self.fork))
    }

    /// Clears the profile's saved conversations updated at or after `since`
    /// (Unix seconds), or all of them when it is absent: the old `chats` rows
    /// (returning how many went) and the Ask sessions in the fork database
    /// with their messages, checkpoints and labels. A failing fork database
    /// never hides the old clear; it is logged without any text.
    pub(crate) fn clear_chats_and_sessions(
        &mut self,
        profile: ProfileId,
        since: Option<i64>,
    ) -> u32 {
        let since_ms = since.map(|since| since.saturating_mul(1000));
        // The labels of old chats that are about to go have no session row.
        let old_ids: Vec<String> = match since_ms {
            Some(since_ms) => self
                .chats(profile, u32::MAX)
                .into_iter()
                .filter(|chat| chat.updated_ms >= since_ms)
                .map(|chat| chat.id)
                .collect(),
            None => Vec::new(),
        };
        let removed = self.clear_chats(profile, since);
        let owner = profile.to_string();
        let cleared = self.with_assist_meta(|conn| -> crate::mail_cache::CacheResult<()> {
            crate::assist_sessions::clear_since(conn, &owner, since_ms)?;
            if since_ms.is_none() {
                crate::assist_meta::prune(conn, &owner, &[])?;
            }
            for id in &old_ids {
                // A session of the same id that stays keeps its label.
                let kept = conn
                    .prepare_cached(
                        "SELECT 1 FROM assist_sessions WHERE profile_id = ?1 AND chat_id = ?2",
                    )?
                    .exists(rusqlite::params![owner, id])?;
                if !kept {
                    crate::assist_meta::delete_meta(conn, &owner, id)?;
                }
            }
            Ok(())
        });
        if !matches!(cleared, Some(Ok(()))) {
            eprintln!("store: clearing Ask sessions failed for profile {profile}");
        }
        removed
    }

    /// Removes every Ask session and label of a deleted profile from the fork
    /// database. Best effort and idempotent: the deletion journal repeats it.
    pub(super) fn purge_profile_sessions(&mut self, profile: ProfileId) {
        let owner = profile.to_string();
        let purged = self.with_assist_meta(|conn| -> crate::mail_cache::CacheResult<()> {
            crate::assist_sessions::delete_profile(conn, &owner)?;
            crate::assist_meta::prune(conn, &owner, &[])?;
            Ok(())
        });
        if !matches!(purged, Some(Ok(()))) {
            eprintln!("store: purging Ask sessions failed for deleted profile {profile}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist_meta::{meta_for, set_pinned, upsert_meta};

    #[test]
    fn labels_are_written_and_read_through_the_hub() {
        let directory = tempfile::tempdir().expect("directory");
        let mut hub = Hub::open(directory.path().to_path_buf()).expect("hub");
        let wrote = hub.with_assist_meta(|conn| {
            upsert_meta(conn, "p1", "c1", "claude_code", "sonnet").unwrap()
                && set_pinned(conn, "p1", "c1", true).unwrap()
        });
        assert_eq!(wrote, Some(true));
        let found = hub
            .with_assist_meta(|conn| meta_for(conn, "p1", &["c1".to_owned()]).unwrap())
            .expect("admitted");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].app, "claude_code");
        assert!(found[0].pinned);
    }

    use crate::assist_sessions::{save_checkpoint, save_messages, Labels};
    use rusqlite::params;

    const P2: &str = "profile-two";

    /// A chat with two messages, a checkpoint and a label.
    fn seed(hub: &mut Hub, profile: &str, chat: &str, now_ms: i64) {
        hub.with_assist_meta(|conn| {
            save_messages(
                conn,
                profile,
                chat,
                Labels {
                    space: "s",
                    title: "t",
                },
                now_ms,
                0,
                &["{}".to_owned(), "{}".to_owned()],
            )
            .unwrap();
            assert!(save_checkpoint(conn, profile, chat, 2, "summary", 10, now_ms).unwrap());
            assert!(upsert_meta(conn, profile, chat, "claude_code", "sonnet").unwrap());
        })
        .expect("admitted");
    }

    /// Sessions, messages, checkpoints and labels of one profile.
    fn counts(hub: &mut Hub, profile: &str) -> [i64; 4] {
        hub.with_assist_meta(|conn| {
            [
                "assist_sessions",
                "assist_messages",
                "assist_compactions",
                "assist_chat_meta",
            ]
            .map(|table| {
                conn.query_row(
                    &format!("SELECT count(*) FROM {table} WHERE profile_id = ?1"),
                    params![profile],
                    |row| row.get(0),
                )
                .unwrap()
            })
        })
        .expect("admitted")
    }

    fn open_hub(directory: &tempfile::TempDir) -> Hub {
        Hub::open(directory.path().to_path_buf()).expect("hub")
    }

    #[test]
    fn clearing_everything_removes_one_profiles_sessions_and_labels_only() {
        let directory = tempfile::tempdir().expect("directory");
        let mut hub = open_hub(&directory);
        let profile = ProfileId::from(10);
        let owner = profile.to_string();
        seed(&mut hub, &owner, "c1", 1_000);
        seed(&mut hub, &owner, "c2", 5_000);
        seed(&mut hub, P2, "c1", 1_000);
        // A label whose chat is not a session (an old-table chat).
        hub.with_assist_meta(|conn| {
            upsert_meta(conn, &owner, "old-chat", "claude_code", "x").unwrap()
        });
        assert_eq!(counts(&mut hub, &owner), [2, 4, 2, 3]);
        hub.clear_chats_and_sessions(profile, None);
        assert_eq!(counts(&mut hub, &owner), [0, 0, 0, 0]);
        assert_eq!(counts(&mut hub, P2), [1, 2, 1, 1]);
    }

    #[test]
    fn clearing_since_a_time_removes_only_newer_sessions() {
        let directory = tempfile::tempdir().expect("directory");
        let mut hub = open_hub(&directory);
        let profile = ProfileId::from(11);
        let owner = profile.to_string();
        seed(&mut hub, &owner, "old", 1_000);
        seed(&mut hub, &owner, "new", 5_000);
        seed(&mut hub, P2, "new", 5_000);
        // `since` is in Unix seconds; the sessions use milliseconds.
        hub.clear_chats_and_sessions(profile, Some(3));
        assert_eq!(counts(&mut hub, &owner), [1, 2, 1, 1]);
        let left: String = hub
            .with_assist_meta(|conn| {
                conn.query_row(
                    "SELECT chat_id FROM assist_sessions WHERE profile_id = ?1",
                    params![owner],
                    |row| row.get(0),
                )
                .unwrap()
            })
            .expect("admitted");
        assert_eq!(left, "old");
        assert_eq!(counts(&mut hub, P2), [1, 2, 1, 1]);
    }

    #[test]
    fn a_failing_fork_database_neither_panics_nor_hides_the_old_clear() {
        let directory = tempfile::tempdir().expect("directory");
        let mut hub = open_hub(&directory);
        let profile = ProfileId::from(13);
        hub.registry.insert(profile);
        assert!(hub.save_chat(profile, "old-1", "space", "Old", 10, "{}"));
        hub.with_assist_meta(|conn| conn.execute_batch("DROP TABLE assist_compactions").unwrap());
        let removed = hub.clear_chats_and_sessions(profile, None);
        assert_eq!(
            removed, 1,
            "the upstream chats clear still reports its count"
        );
        assert!(hub.chats(profile, 10).is_empty());
    }

    #[test]
    fn profile_deletion_removes_the_profiles_sessions_and_labels_only() {
        let directory = tempfile::tempdir().expect("directory");
        let mut hub = open_hub(&directory);
        let profile = ProfileId::from(72);
        let owner = profile.to_string();
        seed(&mut hub, &owner, "c1", 1_000);
        seed(&mut hub, &owner, "c2", 2_000);
        seed(&mut hub, P2, "c1", 1_000);
        hub.save(&zephium_core::session::SessionState::default())
            .unwrap();
        hub.meta
            .execute(
                "INSERT INTO profile_deletion_journal(profile_id,authorized_at,native_erasure_verified,local_unlink_process) VALUES(?1,1,1,NULL)",
                params![owner],
            )
            .unwrap();
        assert!(hub
            .finalize_profile_deletion_requiring_restart_confirmation(profile)
            .is_ok());
        assert_eq!(counts(&mut hub, &owner), [0, 0, 0, 0]);
        assert_eq!(counts(&mut hub, P2), [1, 2, 1, 1]);
    }

    #[test]
    fn read_only_recovery_refuses_like_the_mail_cache() {
        let directory = tempfile::tempdir().expect("directory");
        let mut hub = Hub::open(directory.path().to_path_buf()).expect("hub");
        hub.recovery_required = Some("test".to_owned());
        assert!(hub.with_assist_meta(|_| ()).is_none());
        assert!(hub.with_mail_cache(|_| ()).is_none());
    }
}
