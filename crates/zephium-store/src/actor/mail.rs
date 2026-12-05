//! Fork-owned: the mail cache as seen from outside the actor thread.

use super::{Cmd, SqliteStore};
use crate::mail_cache::{MailCache, MailSearchHit};

impl SqliteStore {
    /// Runs `job` against the mail cache on the storage thread and returns its
    /// result, or `None` when the store is not admitting work, is in recovery,
    /// or did not answer in time.
    pub fn with_mail_cache<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut MailCache<'_>) -> R + Send + 'static,
    ) -> Option<R> {
        self.ask(|reply| {
            Cmd::Mail(Box::new(move |hub| {
                let _ = reply.send(hub.with_mail_cache(job));
            }))
        })
        .flatten()
    }

    /// Searches cached mail headers locally on the storage thread, or returns
    /// `None` when the store is not admitting work, is in recovery, or did not
    /// answer in time.
    pub fn search_mail_cached(
        &self,
        account: Option<String>,
        folder: Option<String>,
        query: String,
        limit: usize,
    ) -> Option<rusqlite::Result<Vec<MailSearchHit>>> {
        self.ask(|reply| {
            Cmd::Mail(Box::new(move |hub| {
                let _ = reply.send(hub.search_mail_cached(
                    account.as_deref(),
                    folder.as_deref(),
                    &query,
                    limit,
                ));
            }))
        })
        .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail_cache::{MailAccountRecord, MailFolderRecord, MailMessageRecord};

    #[test]
    fn the_mail_cache_is_reachable_through_the_actor_and_survives_a_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let account = MailAccountRecord {
            id: "a1".into(),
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
        };
        {
            let store = SqliteStore::open(dir.path()).unwrap();
            let saved = account.clone();
            assert_eq!(
                store.with_mail_cache(move |cache| cache.save_account(&saved).unwrap()),
                Some(true)
            );
            assert_eq!(
                store.with_mail_cache(|cache| cache.accounts().unwrap()),
                Some(vec![account.clone()])
            );
        }
        let store = SqliteStore::open(dir.path()).unwrap();
        assert_eq!(
            store.with_mail_cache(|cache| cache.accounts().unwrap()),
            Some(vec![account])
        );
    }

    #[test]
    fn search_mail_cached_finds_by_sender_and_subject_and_refuses_in_recovery() {
        let dir = tempfile::tempdir().unwrap();
        {
            let store = SqliteStore::open(dir.path()).unwrap();
            let account = MailAccountRecord {
                id: "a1".into(),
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
            };
            let folder = MailFolderRecord {
                path: "INBOX".into(),
                name: "Inbox".into(),
                delimiter: Some("/".into()),
                role: "inbox".into(),
                unread: 1,
                total: 1,
                uid_validity: Some(7),
                uid_next: Some(2),
                highest_modseq: None,
                selectable: true,
            };
            let message = MailMessageRecord {
                uid: 1,
                message_id: Some("<m1@example.com>".into()),
                subject: "Quarterly Budget Review".into(),
                from_json: r#"[{"name":"Lukas Weber","email":"lukas@example.com"}]"#.into(),
                to_json: "[]".into(),
                cc_json: "[]".into(),
                date: Some(1_700_000_000),
                flags: 0,
                size: 512,
                has_attachments: false,
                snippet: String::new(),
                in_reply_to: None,
                references_json: "[]".into(),
            };
            assert_eq!(
                store.with_mail_cache(move |cache| {
                    cache.save_account(&account).unwrap();
                    cache.replace_folders("a1", &[folder]).unwrap();
                    cache
                        .store_headers("a1", "INBOX", Some(7), &[message])
                        .unwrap();
                }),
                Some(())
            );

            let by_subject = store
                .search_mail_cached(None, None, "Budget".into(), 10)
                .unwrap()
                .unwrap();
            assert_eq!(by_subject.len(), 1);
            assert_eq!(by_subject[0].account_id, "a1");
            assert_eq!(by_subject[0].folder, "INBOX");
            assert_eq!(by_subject[0].message.uid, 1);

            let by_sender = store
                .search_mail_cached(Some("a1".into()), Some("INBOX".into()), "Lukas".into(), 10)
                .unwrap()
                .unwrap();
            assert_eq!(by_sender.len(), 1);
            assert_eq!(by_sender[0].message.uid, 1);
        }

        // In recovery mode, search_mail_cached refuses by returning None.
        let mut hub = crate::hub::Hub::open(dir.path().to_path_buf()).unwrap();
        hub.set_recovery_for_test("recovery test");
        assert!(hub.search_mail_cached(None, None, "Budget", 10).is_none());
    }
}
