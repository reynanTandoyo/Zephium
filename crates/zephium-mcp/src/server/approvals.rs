//! The approval broker for outside AI apps (T-989): one shared broker per
//! Zephium. Each request is bound to the app, the tool and the SHA-256 of the
//! canonical arguments, is single use and expires after `APPROVAL_TTL`
//! (expiry means No). Stop all and Disconnect empty it with `revoke_all` and
//! `revoke_app`. The broker only holds state; the card the person sees and the
//! tool run live elsewhere.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::sync::oneshot;

use super::keys::hex_encode;

/// How long the person has to answer.
pub const APPROVAL_TTL: Duration = Duration::from_secs(120);
/// Pending requests of all apps together.
pub const MAX_PENDING_TOTAL: usize = 5;
/// Pending requests of one app.
pub const MAX_PENDING_PER_APP: usize = 2;
/// Finished requests kept so a late `consume` gets a precise answer.
const MAX_FINISHED: usize = 64;

/// What the card shows: a label, rows (From, To, Subject...) and the exact body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub label: String,
    pub rows: Vec<(String, String)>,
    pub body: Option<String>,
}

/// The person's answer, or what ended the request instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Approved,
    Denied,
    Timeout,
    Revoked,
}

/// Why `request` did not queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokerRefusal {
    /// Too many pending requests (or no random source for an id).
    Busy,
}

/// Why `decide` failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecideError {
    /// No such pending request: wrong, already answered or already ended.
    Unknown,
    Expired,
}

/// Why `consume` failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsumeError {
    /// No such id, or it was not approved (denied or still waiting).
    Unknown,
    /// Approved for another tool or other arguments.
    ArgsMismatch,
    AlreadyUsed,
    Expired,
    Revoked,
}

/// A pending request as the card needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingView {
    pub id: String,
    pub app_id: String,
    pub tool: String,
    pub preview: Preview,
    pub expires_in_ms: u64,
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                write_canonical(&map[key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        scalar => out.push_str(&scalar.to_string()),
    }
}

/// SHA-256 over the tool name, a 0x00 byte and the canonical JSON of the
/// arguments (object keys sorted recursively, no whitespace). Key order does
/// not matter; any other change does.
pub fn args_hash(tool: &str, args: &Value) -> [u8; 32] {
    let mut canonical = String::new();
    write_canonical(args, &mut canonical);
    let mut hasher = Sha256::new();
    hasher.update(tool.as_bytes());
    hasher.update([0u8]);
    hasher.update(canonical.as_bytes());
    hasher.finalize().into()
}

enum State {
    Pending(oneshot::Sender<Decision>),
    Approved,
    Used,
    Ended(Decision),
}

struct Entry {
    id: String,
    app_id: String,
    tool: String,
    args_hash: [u8; 32],
    preview: Preview,
    created: Instant,
    expires: Instant,
    state: State,
}

#[derive(Default)]
struct Inner {
    entries: Vec<Entry>,
}

impl Inner {
    /// Times out pending requests that ran out of time and forgets old finished ones.
    fn sweep(&mut self, now: Instant) {
        for entry in &mut self.entries {
            if now >= entry.expires && matches!(entry.state, State::Pending(_)) {
                if let State::Pending(tx) =
                    std::mem::replace(&mut entry.state, State::Ended(Decision::Timeout))
                {
                    let _ = tx.send(Decision::Timeout);
                }
            }
        }
        let keep_for = APPROVAL_TTL * 2;
        self.entries.retain(|e| {
            matches!(e.state, State::Pending(_))
                || now.saturating_duration_since(e.created) < keep_for
        });
        let finished = self
            .entries
            .iter()
            .filter(|e| !matches!(e.state, State::Pending(_)))
            .count();
        let mut excess = finished.saturating_sub(MAX_FINISHED);
        if excess > 0 {
            // Oldest first: entries are in creation order.
            self.entries.retain(|e| {
                if excess > 0 && !matches!(e.state, State::Pending(_)) {
                    excess -= 1;
                    false
                } else {
                    true
                }
            });
        }
    }

    fn end_all(&mut self, mut matches_app: impl FnMut(&Entry) -> bool) -> usize {
        let mut n = 0;
        for entry in &mut self.entries {
            if !matches_app(entry) {
                continue;
            }
            match std::mem::replace(&mut entry.state, State::Ended(Decision::Revoked)) {
                State::Pending(tx) => {
                    let _ = tx.send(Decision::Revoked);
                    n += 1;
                }
                State::Approved => n += 1,
                other => entry.state = other,
            }
        }
        n
    }
}

/// The shared approval broker. Cheap to share behind an `Arc`.
#[derive(Default)]
pub struct Broker {
    inner: Mutex<Inner>,
}

impl Broker {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Queues a request. Returns its id (16 hex characters) and the receiver
    /// that gets the decision. `Busy` above `MAX_PENDING_PER_APP` for the app
    /// or `MAX_PENDING_TOTAL` in total.
    pub fn request(
        &self,
        app_id: &str,
        tool: &str,
        args: &Value,
        preview: Preview,
        now: Instant,
    ) -> Result<(String, oneshot::Receiver<Decision>), BrokerRefusal> {
        let mut inner = self.lock();
        inner.sweep(now);
        let pending = |e: &&Entry| matches!(e.state, State::Pending(_));
        let total = inner.entries.iter().filter(pending).count();
        let per_app = inner
            .entries
            .iter()
            .filter(pending)
            .filter(|e| e.app_id == app_id)
            .count();
        if total >= MAX_PENDING_TOTAL || per_app >= MAX_PENDING_PER_APP {
            return Err(BrokerRefusal::Busy);
        }
        let mut raw = [0u8; 8];
        getrandom::fill(&mut raw).map_err(|_| BrokerRefusal::Busy)?;
        let id = hex_encode(&raw);
        let (tx, rx) = oneshot::channel();
        inner.entries.push(Entry {
            id: id.clone(),
            app_id: app_id.to_owned(),
            tool: tool.to_owned(),
            args_hash: args_hash(tool, args),
            preview,
            created: now,
            expires: now + APPROVAL_TTL,
            state: State::Pending(tx),
        });
        Ok((id, rx))
    }

    /// The requests waiting for an answer, oldest first. Expired ones are
    /// dropped here and their waiters get `Timeout`.
    pub fn pending(&self, now: Instant) -> Vec<PendingView> {
        let mut inner = self.lock();
        inner.sweep(now);
        inner
            .entries
            .iter()
            .filter(|e| matches!(e.state, State::Pending(_)))
            .map(|e| {
                let left = e.expires.saturating_duration_since(now);
                PendingView {
                    id: e.id.clone(),
                    app_id: e.app_id.clone(),
                    tool: e.tool.clone(),
                    preview: e.preview.clone(),
                    expires_in_ms: u64::try_from(left.as_millis()).unwrap_or(u64::MAX),
                }
            })
            .collect()
    }

    /// The person's answer. Only a request that is still pending can be answered.
    pub fn decide(&self, id: &str, approve: bool, now: Instant) -> Result<(), DecideError> {
        let mut inner = self.lock();
        inner.sweep(now);
        let Some(entry) = inner.entries.iter_mut().find(|e| e.id == id) else {
            return Err(DecideError::Unknown);
        };
        match &entry.state {
            State::Pending(_) => {}
            State::Ended(Decision::Timeout) => return Err(DecideError::Expired),
            _ => return Err(DecideError::Unknown),
        }
        let decision = if approve {
            Decision::Approved
        } else {
            Decision::Denied
        };
        let next = if approve {
            State::Approved
        } else {
            State::Ended(Decision::Denied)
        };
        if let State::Pending(tx) = std::mem::replace(&mut entry.state, next) {
            let _ = tx.send(decision);
        }
        Ok(())
    }

    /// Uses an approval once, and only for the tool and arguments that were
    /// previewed. A mismatch does not use it up.
    pub fn consume(
        &self,
        id: &str,
        tool: &str,
        args: &Value,
        now: Instant,
    ) -> Result<(), ConsumeError> {
        let mut inner = self.lock();
        inner.sweep(now);
        let Some(entry) = inner.entries.iter_mut().find(|e| e.id == id) else {
            return Err(ConsumeError::Unknown);
        };
        match entry.state {
            State::Pending(_) | State::Ended(Decision::Denied | Decision::Approved) => {
                Err(ConsumeError::Unknown)
            }
            State::Used => Err(ConsumeError::AlreadyUsed),
            State::Ended(Decision::Timeout) => Err(ConsumeError::Expired),
            State::Ended(Decision::Revoked) => Err(ConsumeError::Revoked),
            State::Approved => {
                if now >= entry.expires {
                    return Err(ConsumeError::Expired);
                }
                if entry.tool != tool || entry.args_hash != args_hash(tool, args) {
                    return Err(ConsumeError::ArgsMismatch);
                }
                entry.state = State::Used;
                Ok(())
            }
        }
    }

    /// Stop all: ends every pending and approved-but-unused request as
    /// `Revoked`. Returns how many it ended.
    pub fn revoke_all(&self) -> usize {
        self.lock().end_all(|_| true)
    }

    /// Disconnect: the same for one app.
    pub fn revoke_app(&self, app_id: &str) -> usize {
        self.lock().end_all(|e| e.app_id == app_id)
    }
}

/// Waits for the decision. No answer within `deadline` is `Timeout`; a sender
/// that went away is `Revoked`.
pub async fn wait(rx: oneshot::Receiver<Decision>, deadline: Duration) -> Decision {
    match tokio::time::timeout(deadline, rx).await {
        Ok(Ok(decision)) => decision,
        Ok(Err(_)) => Decision::Revoked,
        Err(_) => Decision::Timeout,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn preview() -> Preview {
        Preview {
            label: "send this email".to_owned(),
            rows: vec![("To".to_owned(), "me@example.com".to_owned())],
            body: Some("hello".to_owned()),
        }
    }

    fn approved(broker: &Broker, app: &str, tool: &str, args: &Value, now: Instant) -> String {
        let (id, _rx) = broker
            .request(app, tool, args, preview(), now)
            .expect("queued");
        broker.decide(&id, true, now).expect("decided");
        id
    }

    #[test]
    fn args_hash_ignores_key_order_but_not_values_or_tool() {
        let a = json!({"to": ["x"], "opts": {"b": 1, "a": 2}});
        let b = json!({"opts": {"a": 2, "b": 1}, "to": ["x"]});
        assert_eq!(args_hash("mail_send", &a), args_hash("mail_send", &b));
        assert_ne!(args_hash("mail_send", &a), args_hash("mail_draft", &a));
        let c = json!({"to": ["y"], "opts": {"b": 1, "a": 2}});
        assert_ne!(args_hash("mail_send", &a), args_hash("mail_send", &c));
        // Array order matters.
        assert_ne!(
            args_hash("t", &json!({"v": [1, 2]})),
            args_hash("t", &json!({"v": [2, 1]}))
        );
        // The separator keeps (tool, args) pairs apart.
        assert_ne!(args_hash("ab", &json!("c")), args_hash("a", &json!("bc")));
    }

    #[test]
    fn approval_is_bound_to_tool_and_arguments() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({"to": "me@example.com"});
        let id = approved(&broker, "app", "mail_send", &args, now);
        assert_eq!(
            broker.consume(&id, "calendar_respond", &args, now),
            Err(ConsumeError::ArgsMismatch)
        );
        assert_eq!(
            broker.consume(&id, "mail_send", &json!({"to": "other@example.com"}), now),
            Err(ConsumeError::ArgsMismatch)
        );
        // A refused attempt does not use it up; the exact call still works.
        assert_eq!(broker.consume(&id, "mail_send", &args, now), Ok(()));
    }

    #[test]
    fn second_consume_is_already_used() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({"a": 1});
        let id = approved(&broker, "app", "t", &args, now);
        assert_eq!(broker.consume(&id, "t", &args, now), Ok(()));
        assert_eq!(
            broker.consume(&id, "t", &args, now),
            Err(ConsumeError::AlreadyUsed)
        );
    }

    #[test]
    fn consume_after_121_seconds_is_expired() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({});
        let id = approved(&broker, "app", "t", &args, now);
        assert_eq!(
            broker.consume(&id, "t", &args, now + Duration::from_secs(121)),
            Err(ConsumeError::Expired)
        );
    }

    #[test]
    fn unknown_denied_and_pending_ids_cannot_be_consumed() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({});
        assert_eq!(
            broker.consume("0000000000000000", "t", &args, now),
            Err(ConsumeError::Unknown)
        );
        let (pending_id, _rx) = broker
            .request("app", "t", &args, preview(), now)
            .expect("queued");
        assert_eq!(
            broker.consume(&pending_id, "t", &args, now),
            Err(ConsumeError::Unknown)
        );
        let (denied_id, _rx2) = broker
            .request("app", "t", &args, preview(), now)
            .expect("queued");
        broker.decide(&denied_id, false, now).expect("denied");
        assert_eq!(
            broker.consume(&denied_id, "t", &args, now),
            Err(ConsumeError::Unknown)
        );
    }

    #[test]
    fn decide_is_single_and_respects_expiry() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({});
        let (id, _rx) = broker
            .request("app", "t", &args, preview(), now)
            .expect("queued");
        assert_eq!(broker.decide("nope", true, now), Err(DecideError::Unknown));
        assert_eq!(broker.decide(&id, true, now), Ok(()));
        assert_eq!(broker.decide(&id, true, now), Err(DecideError::Unknown));
        assert_eq!(broker.decide(&id, false, now), Err(DecideError::Unknown));

        let (late, _rx2) = broker
            .request("app", "t", &args, preview(), now)
            .expect("queued");
        assert_eq!(
            broker.decide(&late, true, now + APPROVAL_TTL),
            Err(DecideError::Expired)
        );
    }

    #[test]
    fn id_is_16_lowercase_hex_characters() {
        let broker = Broker::new();
        let (id, _rx) = broker
            .request("app", "t", &json!({}), preview(), Instant::now())
            .expect("queued");
        assert_eq!(id.len(), 16);
        assert!(id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    }

    #[test]
    fn pending_lists_requests_and_drops_expired_ones() {
        let broker = Broker::new();
        let now = Instant::now();
        let (id, mut rx) = broker
            .request("app", "mail_send", &json!({}), preview(), now)
            .expect("queued");
        let view = broker.pending(now + Duration::from_secs(20));
        assert_eq!(view.len(), 1);
        assert_eq!(view[0].id, id);
        assert_eq!(view[0].app_id, "app");
        assert_eq!(view[0].tool, "mail_send");
        assert_eq!(view[0].preview, preview());
        assert_eq!(view[0].expires_in_ms, 100_000);
        assert!(broker.pending(now + APPROVAL_TTL).is_empty());
        assert_eq!(rx.try_recv(), Ok(Decision::Timeout));
    }

    #[test]
    fn a_third_pending_request_of_one_app_is_busy() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({});
        let _a = broker
            .request("app", "t", &args, preview(), now)
            .expect("1");
        let _b = broker
            .request("app", "t", &args, preview(), now)
            .expect("2");
        assert_eq!(
            broker.request("app", "t", &args, preview(), now).err(),
            Some(BrokerRefusal::Busy)
        );
        // Another app still has room, until five are pending in total.
        let _c = broker
            .request("two", "t", &args, preview(), now)
            .expect("3");
        let _d = broker
            .request("two", "t", &args, preview(), now)
            .expect("4");
        let _e = broker
            .request("three", "t", &args, preview(), now)
            .expect("5");
        assert_eq!(
            broker.request("three", "t", &args, preview(), now).err(),
            Some(BrokerRefusal::Busy)
        );
        assert_eq!(
            broker.request("four", "t", &args, preview(), now).err(),
            Some(BrokerRefusal::Busy)
        );
    }

    #[test]
    fn answering_frees_a_pending_slot() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({});
        let (id, _rx) = broker
            .request("app", "t", &args, preview(), now)
            .expect("1");
        let _b = broker
            .request("app", "t", &args, preview(), now)
            .expect("2");
        broker.decide(&id, false, now).expect("denied");
        assert!(broker.request("app", "t", &args, preview(), now).is_ok());
    }

    #[tokio::test]
    async fn revoke_all_wakes_waiters_with_revoked_and_kills_approvals() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({});
        let (_id, rx) = broker
            .request("app", "t", &args, preview(), now)
            .expect("queued");
        let waiter = tokio::spawn(wait(rx, Duration::from_secs(30)));
        let ready = approved(&broker, "other", "t", &args, now);
        assert_eq!(broker.revoke_all(), 2);
        assert_eq!(waiter.await.expect("task"), Decision::Revoked);
        assert_eq!(
            broker.consume(&ready, "t", &args, now),
            Err(ConsumeError::Revoked)
        );
        assert!(broker.pending(now).is_empty());
        assert_eq!(broker.revoke_all(), 0);
    }

    #[tokio::test]
    async fn revoke_app_touches_only_that_app() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({});
        let (_a, rx_a) = broker.request("a", "t", &args, preview(), now).expect("a");
        let (_b, _rx_b) = broker.request("b", "t", &args, preview(), now).expect("b");
        assert_eq!(broker.revoke_app("a"), 1);
        assert_eq!(wait(rx_a, Duration::from_secs(1)).await, Decision::Revoked);
        let left = broker.pending(now);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].app_id, "b");
    }

    #[tokio::test]
    async fn wait_returns_timeout_without_a_decision() {
        let broker = Broker::new();
        let (_id, rx) = broker
            .request("app", "t", &json!({}), preview(), Instant::now())
            .expect("queued");
        assert_eq!(wait(rx, Duration::from_millis(20)).await, Decision::Timeout);
    }

    #[tokio::test]
    async fn wait_returns_the_decision_and_revoked_for_a_dropped_sender() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({});
        let (id, rx) = broker
            .request("app", "t", &args, preview(), now)
            .expect("1");
        broker.decide(&id, true, now).expect("approved");
        assert_eq!(wait(rx, Duration::from_secs(1)).await, Decision::Approved);

        let (tx, rx) = oneshot::channel::<Decision>();
        drop(tx);
        assert_eq!(wait(rx, Duration::from_secs(1)).await, Decision::Revoked);
    }

    #[test]
    fn finished_requests_are_forgotten_after_twice_the_ttl() {
        let broker = Broker::new();
        let now = Instant::now();
        let args = json!({});
        let id = approved(&broker, "app", "t", &args, now);
        assert_eq!(
            broker.consume(&id, "t", &args, now + APPROVAL_TTL * 2),
            Err(ConsumeError::Unknown)
        );
    }
}
