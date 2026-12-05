mod fake_imap;

use std::sync::Arc;
use std::time::Instant;

use zephium_mail::auth::{AuthKind, Credential};
use zephium_mail::engine::MailEngine;
use zephium_mail::error::Result;
use zephium_mail::model::{Account, Endpoint, Security};
use zephium_mail::smtp::SmtpSender;
use zephium_mail::vault::{MemoryVault, PasswordVault};

use fake_imap::{simple, FakeConnector, FolderData, PASSWORD};

/// Ceiling for commands sent when listing 50 Gmail-like folders (baseline before optimisation).
const FOLDER_LIST_MAX_COMMANDS: usize = 60;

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
async fn folder_list_command_count_and_500_header_baseline() {
    let mut folders = Vec::with_capacity(50);
    let mut inbox = FolderData::new("INBOX", "INBOX", "\\HasNoChildren");
    for i in 0..500 {
        let subject = format!("Msg {i}");
        inbox.add(&[], &simple("a@example.com", &subject, "Body"));
    }
    folders.push(inbox);
    for i in 1..50 {
        let name: &'static str = Box::leak(format!("Label/{i}").into_boxed_str());
        folders.push(FolderData::new(name, name, "\\HasNoChildren"));
    }

    let fake = FakeConnector::new(folders);
    fake.latency(20);
    let vault = Arc::new(MemoryVault::default());
    vault.set("acc-1", PASSWORD).unwrap();
    let engine = MailEngine::new(fake.clone(), vault, Arc::new(NoopSmtp));
    let acct = account();

    let list_started = Instant::now();
    let listed = engine.folders(&acct).await.unwrap();
    let list_ms = list_started.elapsed().as_millis();
    let commands_sent = fake.log().len();
    assert_eq!(listed.len(), 50);
    assert!(
        commands_sent <= FOLDER_LIST_MAX_COMMANDS,
        "commands_sent={commands_sent} exceeded ceiling {FOLDER_LIST_MAX_COMMANDS}"
    );

    let headers_started = Instant::now();
    let (page, timings) = engine
        .headers_timed(&acct, "INBOX", None, 500)
        .await
        .unwrap();
    let headers_ms = headers_started.elapsed().as_millis();
    assert!(!page.messages.is_empty());
    eprintln!(
        "perf_budget baseline: folders={} commands={} list_ms={} headers_count={} headers_ms={} timings={:?}",
        listed.len(),
        commands_sent,
        list_ms,
        page.messages.len(),
        headers_ms,
        timings
    );
}
