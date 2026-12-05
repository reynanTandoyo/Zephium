mod fake_imap;

use std::sync::Arc;
use std::time::Instant;

use zephium_mail::auth::{AuthKind, Credential};
use zephium_mail::engine::MailEngine;
use zephium_mail::error::{MailError, Result};
use zephium_mail::model::{Account, Endpoint, Security};
use zephium_mail::smtp::SmtpSender;
use zephium_mail::vault::{MemoryVault, PasswordVault};

use fake_imap::{simple, FakeConnector, FolderData, Hostile, PASSWORD};

/// Ceiling for commands sent when listing 50 Gmail-like folders (baseline before optimisation).
const FOLDER_LIST_MAX_COMMANDS: usize = 60;

/// Ceiling when the server has `LIST-STATUS` (T-402): `CAPABILITY`, `LOGIN`
/// and one combined `LIST`.
const FOLDER_LIST_MAX_COMMANDS_LIST_STATUS: usize = 3;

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

/// 50 folders as a Gmail-like account has them: an inbox with unread mail,
/// special-use folders, a parent that cannot be selected and plain labels.
fn fifty_folders() -> Vec<FolderData> {
    let mut inbox = FolderData::new("INBOX", "INBOX", "\\HasNoChildren");
    for i in 0..7 {
        let flags: &[&str] = if i % 2 == 0 { &[] } else { &["\\Seen"] };
        inbox.add(flags, &simple("a@example.com", &format!("Msg {i}"), "Body"));
    }
    let mut sent = FolderData::new("[Gmail]/Sent Mail", "[Gmail]/Sent Mail", "\\Sent");
    sent.add(&["\\Seen"], &simple("me@example.com", "Out", "Body"));
    let mut folders = vec![
        inbox,
        FolderData::new("[Gmail]", "[Gmail]", "\\Noselect \\HasChildren"),
        sent,
        FolderData::new("[Gmail]/Trash", "[Gmail]/Trash", "\\Trash"),
        FolderData::new("Entwürfe", "Entw&APw-rfe", "\\HasNoChildren"),
    ];
    for i in folders.len()..50 {
        let name: &'static str = Box::leak(format!("Label/{i}").into_boxed_str());
        let mut label = FolderData::new(name, name, "\\HasNoChildren");
        if i % 5 == 0 {
            label.add(&[], &simple("b@example.com", "Labelled", "Body"));
        }
        folders.push(label);
    }
    folders
}

fn engine_over(fake: &Arc<FakeConnector>) -> MailEngine {
    let vault = Arc::new(MemoryVault::default());
    vault.set("acc-1", PASSWORD).unwrap();
    MailEngine::new(fake.clone(), vault, Arc::new(NoopSmtp))
}

#[tokio::test]
async fn list_status_lists_fifty_folders_in_three_commands_with_identical_rows() {
    let plain = FakeConnector::new(fifty_folders());
    let expected = engine_over(&plain).folders(&account()).await.unwrap();
    let plain_commands = plain.log().len();

    let combined = FakeConnector::new(fifty_folders());
    combined.list_status(true);
    let listed = engine_over(&combined).folders(&account()).await.unwrap();
    let log = combined.log();

    assert_eq!(listed, expected);
    assert_eq!(listed.len(), 50);
    assert!(
        log.len() <= FOLDER_LIST_MAX_COMMANDS_LIST_STATUS,
        "commands={log:?} exceeded {FOLDER_LIST_MAX_COMMANDS_LIST_STATUS}"
    );
    assert!(log.iter().all(|command| !command.starts_with("STATUS")));
    assert!(log.iter().any(|command| command.contains("RETURN (STATUS")));
    // The counts really came from the combined answer.
    let inbox = listed.iter().find(|folder| folder.path == "INBOX").unwrap();
    assert_eq!((inbox.unread, inbox.total), (4, 7));
    assert_eq!(inbox.uid_validity, Some(7));
    assert_eq!(inbox.highest_modseq, Some(42));
    let parent = listed
        .iter()
        .find(|folder| folder.path == "[Gmail]")
        .unwrap();
    assert!(!parent.selectable);
    assert_eq!((parent.unread, parent.total, parent.uid_next), (0, 0, None));
    assert!(listed.iter().any(|folder| folder.path == "Entwürfe"));
    eprintln!(
        "perf_budget list-status: commands={} (plain {plain_commands})",
        log.len()
    );
}

#[tokio::test]
async fn without_list_status_the_listing_is_unchanged() {
    let fake = FakeConnector::new(fifty_folders());
    let listed = engine_over(&fake).folders(&account()).await.unwrap();
    let log = fake.log();
    assert_eq!(listed.len(), 50);
    assert!(log.iter().all(|command| !command.contains("RETURN")));
    // One STATUS per selectable folder, as before.
    let statuses = log.iter().filter(|c| c.starts_with("STATUS")).count();
    assert_eq!(statuses, 49);
    assert!(log.len() <= FOLDER_LIST_MAX_COMMANDS);
}

#[tokio::test]
async fn a_status_for_a_folder_never_listed_is_a_protocol_error() {
    let fake = FakeConnector::new(fifty_folders());
    fake.list_status(true).hostile(Hostile::StatusForUnlisted);
    let outcome = engine_over(&fake).folders(&account()).await;
    assert_eq!(outcome, Err(MailError::Protocol));
}

#[tokio::test]
async fn a_refused_combined_listing_falls_back_to_one_status_per_folder() {
    let plain = FakeConnector::new(fifty_folders());
    let expected = engine_over(&plain).folders(&account()).await.unwrap();

    let fake = FakeConnector::new(fifty_folders());
    fake.list_status(true).hostile(Hostile::RefuseListStatus);
    let listed = engine_over(&fake).folders(&account()).await.unwrap();
    assert_eq!(listed, expected);
    let log = fake.log();
    assert!(log.iter().any(|command| command.contains("RETURN (STATUS")));
    assert_eq!(log.iter().filter(|c| c.starts_with("STATUS")).count(), 49);
    // The refusal kept the connection in step: no second login.
    assert_eq!(fake.connections(), 1);
}
