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

    #[test]
    fn read_only_recovery_refuses_like_the_mail_cache() {
        let directory = tempfile::tempdir().expect("directory");
        let mut hub = Hub::open(directory.path().to_path_buf()).expect("hub");
        hub.recovery_required = Some("test".to_owned());
        assert!(hub.with_assist_meta(|_| ()).is_none());
        assert!(hub.with_mail_cache(|_| ()).is_none());
    }
}
