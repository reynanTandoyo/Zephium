//! Fork-owned: the saved-conversation labels as seen from outside the actor
//! thread.

use super::{Cmd, SqliteStore};

impl SqliteStore {
    /// Runs `job` against the fork database connection on the storage thread
    /// and returns its result, or `None` when the store is not admitting work,
    /// is in recovery, or did not answer in time. The functions of
    /// [`crate::assist_meta`] take that connection.
    pub fn with_assist_meta<R: Send + 'static>(
        &self,
        job: impl FnOnce(&rusqlite::Connection) -> R + Send + 'static,
    ) -> Option<R> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.with_assist_meta(job));
            }))
        })
        .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist_meta::{meta_for, set_pinned, set_title, upsert_meta};

    #[test]
    fn labels_are_reachable_through_the_actor_and_survive_a_reopen() {
        let dir = tempfile::tempdir().unwrap();
        {
            let store = SqliteStore::open(dir.path()).unwrap();
            let written = store.with_assist_meta(|conn| {
                upsert_meta(conn, "p1", "c1", "antigravity", "gemini").unwrap()
                    && set_pinned(conn, "p1", "c1", true).unwrap()
                    && set_title(conn, "p1", "c1", "Pricing").unwrap()
            });
            assert_eq!(written, Some(true));
        }
        let store = SqliteStore::open(dir.path()).unwrap();
        let found = store
            .with_assist_meta(|conn| meta_for(conn, "p1", &["c1".to_owned()]).unwrap())
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].app, "antigravity");
        assert_eq!(found[0].model, "gemini");
        assert!(found[0].pinned);
        assert_eq!(found[0].title, "Pricing");
    }
}
