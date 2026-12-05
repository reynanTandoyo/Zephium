mod fake_imap;

use std::sync::Arc;

use zephium_mail::auth::{AuthKind, Credential};
use zephium_mail::engine::MailEngine;
use zephium_mail::error::{MailError, Result};
use zephium_mail::model::{Account, Endpoint, Security};
use zephium_mail::smtp::SmtpSender;
use zephium_mail::vault::{MemoryVault, PasswordVault};

use fake_imap::{simple, standard_folders, FakeConnector, PASSWORD};

struct NoopSmtp;

impl SmtpSender for NoopSmtp {
    fn check<'a>(
        &'a self,
        _endpoint: &'a Endpoint,
        _username: &'a str,
        _credential: &'a Credential,
    ) -> futures::future::BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }

    fn send<'a>(
        &'a self,
        _endpoint: &'a Endpoint,
        _username: &'a str,
        _credential: &'a Credential,
        _raw: &'a zephium_mail::smtp::Composed,
    ) -> futures::future::BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
}

fn account() -> Account {
    Account {
        id: "acc-1".into(),
        display_name: "Me".into(),
        email: "me@example.com".into(),
        imap: Endpoint {
            host: "imap.example.com".into(),
            port: 993,
            security: Security::Tls,
        },
        smtp: Endpoint {
            host: "smtp.example.com".into(),
            port: 465,
            security: Security::Tls,
        },
        username: "me@example.com".into(),
        colour: "#3366cc".into(),
        signature: String::new(),
        save_sent_copy: true,
        auth: AuthKind::Password,
    }
}

#[tokio::test]
async fn headers_timed_reports_phase_durations_and_proves_session_reuse() {
    let mut folders = standard_folders();
    folders[0].add(&[], &simple("a@example.com", "Hello", "Body"));
    let fake = FakeConnector::new(folders);
    fake.latency(40);

    let vault = Arc::new(MemoryVault::default());
    vault.set("acc-1", PASSWORD).unwrap();
    let engine = MailEngine::new(fake.clone(), vault, Arc::new(NoopSmtp));
    let acct = account();

    let (page1, t1) = engine
        .headers_timed(&acct, "INBOX", None, 20)
        .await
        .unwrap();
    assert_eq!(page1.messages.len(), 1);
    assert!(!t1.reused);
    assert!(t1.connect_ms > 0, "expected connect_ms > 0, got {t1:?}");
    assert!(t1.select_ms > 0, "expected select_ms > 0, got {t1:?}");
    assert!(t1.fetch_ms > 0, "expected fetch_ms > 0, got {t1:?}");
    assert_eq!(fake.connections(), 1);

    let (page2, t2) = engine
        .headers_timed(&acct, "INBOX", None, 20)
        .await
        .unwrap();
    assert_eq!(page2.messages.len(), 1);
    assert!(t2.reused);
    assert_eq!(t2.connect_ms, 0);
    assert_eq!(fake.connections(), 1);
}

#[tokio::test]
async fn headers_timed_returns_error_on_refused_login() {
    let fake = FakeConnector::new(standard_folders());
    fake.latency(10);
    let vault = Arc::new(MemoryVault::default());
    vault.set("acc-1", "wrong-password").unwrap();
    let engine = MailEngine::new(fake, vault, Arc::new(NoopSmtp));

    let err = engine
        .headers_timed(&account(), "INBOX", None, 20)
        .await
        .unwrap_err();
    assert_eq!(err, MailError::AuthFailed);
}
