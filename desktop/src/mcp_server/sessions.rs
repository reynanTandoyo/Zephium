//! The open sessions of outside AI apps (T-1055). Each session has a stop
//! signal; ending a session sends it, and the session task closes its pipe.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use tokio::sync::watch;
use zephium_mcp::server::handshake::HandshakeRefusal;
use zephium_mcp::server::limits::{MAX_SESSIONS_PER_APP, MAX_SESSIONS_TOTAL};

struct Entry {
    app_id: String,
    stop: watch::Sender<bool>,
}

#[derive(Default)]
struct Inner {
    next: u64,
    entries: HashMap<u64, Entry>,
}

/// The registry of open sessions.
#[derive(Default)]
pub(super) struct Sessions {
    inner: Mutex<Inner>,
}

/// One registered session. Dropping it removes the session from the registry.
pub(super) struct Ticket<'a> {
    sessions: &'a Sessions,
    id: u64,
    stop: watch::Receiver<bool>,
}

impl Ticket<'_> {
    /// Waits until the session is ended (by Stop all, a private window or the
    /// registry going away). Returns at once when it already was.
    pub(super) async fn ended(&mut self) {
        let _ = self.stop.wait_for(|stop| *stop).await;
    }
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        self.sessions.lock().entries.remove(&self.id);
    }
}

impl Sessions {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Open sessions of all apps, and of `app_id`.
    pub(super) fn counts(&self, app_id: Option<&str>) -> (usize, usize) {
        let inner = self.lock();
        let per_app = app_id.map_or(0, |id| {
            inner.entries.values().filter(|e| e.app_id == id).count()
        });
        (inner.entries.len(), per_app)
    }

    /// Registers a session of `app_id`. `Busy` at the session limits, checked
    /// again here because two handshakes may finish at the same time.
    pub(super) fn register(&self, app_id: &str) -> Result<Ticket<'_>, HandshakeRefusal> {
        let mut inner = self.lock();
        let per_app = inner
            .entries
            .values()
            .filter(|e| e.app_id == app_id)
            .count();
        if inner.entries.len() >= MAX_SESSIONS_TOTAL || per_app >= MAX_SESSIONS_PER_APP {
            return Err(HandshakeRefusal::Busy);
        }
        inner.next += 1;
        let id = inner.next;
        let (stop, receiver) = watch::channel(false);
        inner.entries.insert(
            id,
            Entry {
                app_id: app_id.to_owned(),
                stop,
            },
        );
        Ok(Ticket {
            sessions: self,
            id,
            stop: receiver,
        })
    }

    /// Ends every open session and returns how many there were.
    pub(super) fn end_all(&self) -> usize {
        let ended: Vec<Entry> = self.lock().entries.drain().map(|(_, e)| e).collect();
        for entry in &ended {
            let _ = entry.stop.send(true);
        }
        ended.len()
    }

    /// Ends every open session of `app_id` and returns how many there were.
    /// Disconnect uses it (T-1061).
    pub(super) fn end_app(&self, app_id: &str) -> usize {
        let ended: Vec<Entry> = {
            let mut inner = self.lock();
            let ids: Vec<u64> = inner
                .entries
                .iter()
                .filter(|(_, e)| e.app_id == app_id)
                .map(|(id, _)| *id)
                .collect();
            ids.into_iter()
                .filter_map(|id| inner.entries.remove(&id))
                .collect()
        };
        for entry in &ended {
            let _ = entry.stop.send(true);
        }
        ended.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const A: &str = "0123456789abcdef01234567";
    const B: &str = "fedcba987654321012345678";

    #[test]
    fn register_counts_and_drop_unregisters() {
        let sessions = Sessions::default();
        let first = sessions.register(A).expect("first");
        let _second = sessions.register(B).expect("second");
        assert_eq!(sessions.counts(Some(A)), (2, 1));
        assert_eq!(sessions.counts(None), (2, 0));
        drop(first);
        assert_eq!(sessions.counts(Some(A)), (1, 0));
    }

    #[test]
    fn register_refuses_above_the_limits() {
        let sessions = Sessions::default();
        let per_app: Vec<_> = (0..MAX_SESSIONS_PER_APP)
            .map(|_| sessions.register(A).expect("slot"))
            .collect();
        assert_eq!(sessions.register(A).err(), Some(HandshakeRefusal::Busy));
        let others: Vec<_> = (per_app.len()..MAX_SESSIONS_TOTAL)
            .map(|i| {
                let id = format!("{i:024x}");
                sessions.register(&id).expect("slot")
            })
            .collect();
        assert_eq!(sessions.register(B).err(), Some(HandshakeRefusal::Busy));
        drop(others);
        drop(per_app);
        assert!(sessions.register(A).is_ok());
    }

    #[tokio::test]
    async fn end_all_ends_every_session_and_counts_them() {
        let sessions = Sessions::default();
        let mut first = sessions.register(A).expect("first");
        let mut second = sessions.register(B).expect("second");
        assert_eq!(sessions.end_all(), 2);
        assert_eq!(sessions.counts(None), (0, 0));
        tokio::time::timeout(Duration::from_secs(1), first.ended())
            .await
            .expect("first ended");
        tokio::time::timeout(Duration::from_secs(1), second.ended())
            .await
            .expect("second ended");
        // Dropping an already ended ticket is harmless.
        drop(first);
        drop(second);
        assert_eq!(sessions.end_all(), 0);
    }

    #[tokio::test]
    async fn end_app_ends_only_that_apps_sessions() {
        let sessions = Sessions::default();
        let mut first = sessions.register(A).expect("first");
        let mut second = sessions.register(A).expect("second");
        let mut other = sessions.register(B).expect("other");
        assert_eq!(sessions.end_app(A), 2);
        assert_eq!(sessions.counts(Some(A)), (1, 0));
        tokio::time::timeout(Duration::from_secs(1), first.ended())
            .await
            .expect("first ended");
        tokio::time::timeout(Duration::from_secs(1), second.ended())
            .await
            .expect("second ended");
        let waited = tokio::time::timeout(Duration::from_millis(50), other.ended()).await;
        assert!(waited.is_err(), "the other app keeps its session");
        assert_eq!(sessions.end_app(A), 0);
    }

    #[tokio::test]
    async fn a_live_session_is_not_ended() {
        let sessions = Sessions::default();
        let mut ticket = sessions.register(A).expect("ticket");
        let waited = tokio::time::timeout(Duration::from_millis(50), ticket.ended()).await;
        assert!(waited.is_err(), "a session ends only when asked");
    }
}
