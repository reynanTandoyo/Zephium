//! Fork-owned (T-706): messages scheduled to be sent later. Each row holds
//! the whole message sealed by the caller; the store never sees it readable.

use rusqlite::{params, OptionalExtension};

use super::{CacheResult, MailCache};

/// Scheduled messages kept across every account.
pub const MAX_SCHEDULED: usize = 50;
/// Largest sealed message accepted (attachments included).
pub const MAX_SCHEDULED_SEALED_BYTES: usize = 80 * 1024 * 1024;

/// One scheduled message as stored.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScheduledRecord {
    /// Opaque id chosen by the caller.
    pub id: String,
    /// The account that sends it.
    pub account_id: String,
    /// When it is due, Unix seconds.
    pub send_at: i64,
    /// When it was scheduled, Unix seconds.
    pub created_at: i64,
    /// Failed tries so far.
    pub attempts: u32,
    /// Why the last try failed (a closed error code), if it did.
    pub failure: Option<String>,
    /// The sealed message.
    pub sealed: Vec<u8>,
}

fn id_ok(id: &str) -> bool {
    (1..=64).contains(&id.len())
}

impl MailCache<'_> {
    /// Adds a scheduled message. Returns `false` when the list is full, the id
    /// is taken or malformed, the sealed bytes are out of bounds or the
    /// account is not stored.
    pub fn schedule(&mut self, record: &ScheduledRecord) -> CacheResult<bool> {
        let bytes = record.sealed.len();
        if !id_ok(&record.id) || !(29..=MAX_SCHEDULED_SEALED_BYTES).contains(&bytes) {
            return Ok(false);
        }
        let tx = self.conn.transaction()?;
        let count: i64 = tx.query_row("SELECT count(*) FROM mail_scheduled", [], |r| r.get(0))?;
        let account: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM mail_accounts WHERE id = ?1)",
            [&record.account_id],
            |r| r.get(0),
        )?;
        if count >= MAX_SCHEDULED as i64 || !account {
            return Ok(false);
        }
        let added = tx.execute(
            "INSERT OR IGNORE INTO mail_scheduled
                 (id, account_id, send_at, created_at, attempts, failure, draft_sealed)
             VALUES (?1, ?2, ?3, ?4, 0, NULL, ?5)",
            params![
                record.id,
                record.account_id,
                record.send_at,
                record.created_at,
                record.sealed
            ],
        )?;
        tx.commit()?;
        Ok(added == 1)
    }

    /// Every scheduled message, soonest first.
    pub fn scheduled(&self) -> CacheResult<Vec<ScheduledRecord>> {
        let mut statement = self.conn.prepare(
            "SELECT id, account_id, send_at, created_at, attempts, failure, draft_sealed
             FROM mail_scheduled ORDER BY send_at, id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(ScheduledRecord {
                id: row.get(0)?,
                account_id: row.get(1)?,
                send_at: row.get(2)?,
                created_at: row.get(3)?,
                attempts: row.get(4)?,
                failure: row.get(5)?,
                sealed: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    /// One scheduled message.
    pub fn scheduled_one(&self, id: &str) -> CacheResult<Option<ScheduledRecord>> {
        self.conn
            .query_row(
                "SELECT id, account_id, send_at, created_at, attempts, failure, draft_sealed
                 FROM mail_scheduled WHERE id = ?1",
                [id],
                |row| {
                    Ok(ScheduledRecord {
                        id: row.get(0)?,
                        account_id: row.get(1)?,
                        send_at: row.get(2)?,
                        created_at: row.get(3)?,
                        attempts: row.get(4)?,
                        failure: row.get(5)?,
                        sealed: row.get(6)?,
                    })
                },
            )
            .optional()
    }

    /// Ids of the messages due at `now` that have not failed for good, soonest
    /// first, at most `limit`.
    pub fn scheduled_due(
        &self,
        now: i64,
        max_attempts: u32,
        limit: usize,
    ) -> CacheResult<Vec<String>> {
        let mut statement = self.conn.prepare(
            "SELECT id FROM mail_scheduled WHERE send_at <= ?1 AND attempts < ?2
             ORDER BY send_at, id LIMIT ?3",
        )?;
        let rows =
            statement.query_map(params![now, max_attempts, limit as i64], |row| row.get(0))?;
        rows.collect()
    }

    /// The soonest time any message is due, if one is waiting to be tried.
    pub fn next_scheduled(&self, max_attempts: u32) -> CacheResult<Option<i64>> {
        self.conn.query_row(
            "SELECT min(send_at) FROM mail_scheduled WHERE attempts < ?1",
            [max_attempts],
            |row| row.get(0),
        )
    }

    /// Records a failed try: the attempt count grows and the next try waits
    /// until `retry_at`.
    pub fn scheduled_failed(
        &mut self,
        id: &str,
        failure: &str,
        retry_at: i64,
    ) -> CacheResult<bool> {
        let code: String = failure.chars().take(32).collect();
        let changed = self.conn.execute(
            "UPDATE mail_scheduled SET attempts = min(attempts + 1, 1000), failure = ?2,
                 send_at = ?3 WHERE id = ?1",
            params![
                id,
                if code.is_empty() {
                    "internal".to_owned()
                } else {
                    code
                },
                retry_at
            ],
        )?;
        Ok(changed == 1)
    }

    /// Moves a message to another time and clears its failures (the person
    /// chose it again).
    pub fn reschedule(&mut self, id: &str, send_at: i64) -> CacheResult<bool> {
        let changed = self.conn.execute(
            "UPDATE mail_scheduled SET send_at = ?2, attempts = 0, failure = NULL WHERE id = ?1",
            params![id, send_at],
        )?;
        Ok(changed == 1)
    }

    /// Removes a scheduled message (sent, cancelled or opened for editing).
    pub fn unschedule(&mut self, id: &str) -> CacheResult<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM mail_scheduled WHERE id = ?1", [id])?;
        Ok(changed == 1)
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;
    use crate::fork_migrations::FORK_META;
    use crate::mail_cache::MailAccountRecord;
    use crate::migrations::apply;

    fn cache_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        conn
    }

    fn account(id: &str) -> MailAccountRecord {
        MailAccountRecord {
            id: id.into(),
            display_name: "Ann".into(),
            email: "ann@example.com".into(),
            imap_host: "imap.example.com".into(),
            imap_port: 993,
            imap_security: "tls".into(),
            smtp_host: "smtp.example.com".into(),
            smtp_port: 465,
            smtp_security: "tls".into(),
            username: "ann".into(),
            colour: "#336699".into(),
            signature: String::new(),
            save_sent_copy: true,
        }
    }

    fn record(id: &str, at: i64) -> ScheduledRecord {
        ScheduledRecord {
            id: id.into(),
            account_id: "a1".into(),
            send_at: at,
            created_at: 1,
            attempts: 0,
            failure: None,
            sealed: vec![7; 40],
        }
    }

    #[test]
    fn scheduled_messages_come_due_in_order_and_retry_until_they_give_up() {
        let mut conn = cache_conn();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        assert!(cache.schedule(&record("late", 300)).unwrap());
        assert!(cache.schedule(&record("soon", 100)).unwrap());
        // The same id, a short blob or an unknown account are refused.
        assert!(!cache.schedule(&record("soon", 50)).unwrap());
        assert!(!cache
            .schedule(&ScheduledRecord {
                sealed: vec![1; 3],
                ..record("x", 1)
            })
            .unwrap());
        assert!(!cache
            .schedule(&ScheduledRecord {
                account_id: "nobody".into(),
                ..record("y", 1)
            })
            .unwrap());

        assert_eq!(cache.next_scheduled(3).unwrap(), Some(100));
        assert_eq!(cache.scheduled_due(200, 3, 10).unwrap(), vec!["soon"]);
        assert_eq!(
            cache.scheduled_due(400, 3, 10).unwrap(),
            vec!["soon", "late"]
        );

        for retry in 1..=3 {
            assert!(cache
                .scheduled_failed("soon", "offline", 100 + retry)
                .unwrap());
        }
        let failed = cache.scheduled_one("soon").unwrap().unwrap();
        assert_eq!(
            (failed.attempts, failed.failure.as_deref()),
            (3, Some("offline"))
        );
        // Given up: no longer due, but still listed for the person.
        assert_eq!(cache.scheduled_due(400, 3, 10).unwrap(), vec!["late"]);
        assert_eq!(cache.scheduled().unwrap().len(), 2);
        // Choosing a new time tries again from the start.
        assert!(cache.reschedule("soon", 500).unwrap());
        assert_eq!(cache.scheduled_one("soon").unwrap().unwrap().attempts, 0);

        assert!(cache.unschedule("late").unwrap());
        assert!(!cache.unschedule("late").unwrap());
        assert_eq!(cache.scheduled().unwrap().len(), 1);
    }

    #[test]
    fn scheduled_messages_are_bounded_and_go_with_their_account() {
        let mut conn = cache_conn();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        for at in 0..MAX_SCHEDULED {
            assert!(cache
                .schedule(&record(&format!("m{at}"), at as i64))
                .unwrap());
        }
        assert!(!cache.schedule(&record("one-more", 1)).unwrap());
        cache.remove_account("a1").unwrap();
        assert!(cache.scheduled().unwrap().is_empty());
    }
}
