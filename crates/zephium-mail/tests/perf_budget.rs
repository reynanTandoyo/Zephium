mod fake_imap;

use std::sync::Arc;
use std::time::{Duration, Instant};

use zephium_mail::auth::{AuthKind, Credential};
use zephium_mail::engine::{MailEngine, KEEP_ALIVE_IDLE};
use zephium_mail::error::{MailError, Result};
use zephium_mail::limits::MAX_FOLDERS;
use zephium_mail::mime;
use zephium_mail::model::{Account, Endpoint, Folder, FolderRole, Security};
use zephium_mail::smtp::SmtpSender;
use zephium_mail::vault::{MemoryVault, PasswordVault};

use fake_imap::{simple, standard_folders, FakeConnector, FolderData, Hostile, PASSWORD};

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

/// A message whose header carries 60 trace lines the list never shows, a
/// folded subject and a quoted-printable body.
fn heavy_message() -> Vec<u8> {
    let mut raw = String::new();
    for i in 0..60 {
        raw.push_str(&format!(
            "Received: from mx{i}.example.net (mx{i}.example.net [192.0.2.{i}]) by mail.example.com\r\n with ESMTPS id {i:08x}; Wed, 13 Nov 2024 12:00:{:02} +0000\r\n",
            i % 60
        ));
        if i % 3 == 0 {
            raw.push_str(&format!("X-Trace-{i}: {}\r\n", "t".repeat(60)));
        }
    }
    raw.push_str(
        "From: Ann Example <ann@example.org>\r\nTo: me@example.com\r\nCc: Bob <bob@example.org>\r\n\
         Subject: Quarterly plan for the\r\n whole team\r\nDate: Wed, 13 Nov 2024 12:00:00 +0000\r\n\
         Message-ID: <plan@example.org>\r\nIn-Reply-To: <earlier@example.org>\r\n\
         References: <first@example.org> <earlier@example.org>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\
         List-ID: <team.example.org>\r\n\r\nCaf=C3=A9 au lait at ten.\r\n",
    );
    raw.into_bytes()
}

fn split_raw(raw: &[u8]) -> (&[u8], &[u8]) {
    let at = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map_or(raw.len(), |p| p + 4);
    raw.split_at(at)
}

#[tokio::test]
async fn a_list_row_from_the_needed_fields_equals_the_row_from_the_whole_header() {
    let raw = heavy_message();
    let mut inbox = FolderData::new("INBOX", "INBOX", "\\HasNoChildren");
    inbox.add(&[], &raw);
    let fake = FakeConnector::new(vec![inbox]);
    let engine = engine_over(&fake);
    let (page, _) = engine
        .headers_timed(&account(), "INBOX", None, 50)
        .await
        .unwrap();
    assert_eq!(page.messages.len(), 1);
    let row = &page.messages[0];

    // The old path parsed the whole header and the same body probe.
    let (head, body) = split_raw(&raw);
    let mut expected = mime::parse_list_header(head, Some(&body[..body.len().min(1024)])).unwrap();
    expected.uid = row.uid;
    expected.flags = row.flags;
    expected.size = row.size;
    assert_eq!(*row, expected);
    assert_eq!(row.subject, "Quarterly plan for the whole team");
    assert_eq!(row.snippet, "Café au lait at ten.");
    assert_eq!(row.references.len(), 2);

    // What came over the wire is well under 40% of the header alone.
    let fetched = fake.fetched_bytes();
    assert!(
        fetched * 10 < u64::try_from(head.len()).unwrap() * 4,
        "fetched {fetched} bytes for a {} byte header",
        head.len()
    );
    assert!(fake
        .log()
        .iter()
        .any(|command| command.contains("BODY.PEEK[HEADER.FIELDS (")));
    eprintln!(
        "perf_budget header fields: fetched={fetched} full_header={}",
        head.len()
    );
}

#[tokio::test]
async fn a_message_without_a_subject_still_makes_a_row() {
    let raw = b"From: a@example.com\r\nTo: me@example.com\r\nDate: Wed, 13 Nov 2024 12:00:00 +0000\r\nMessage-ID: <nosub@x>\r\n\r\nHello\r\n";
    let mut inbox = FolderData::new("INBOX", "INBOX", "\\HasNoChildren");
    inbox.add(&[], raw);
    inbox.add(&[], &simple("b@example.com", "Second", "Body"));
    let fake = FakeConnector::new(vec![inbox]);
    let (page, _) = engine_over(&fake)
        .headers_timed(&account(), "INBOX", None, 50)
        .await
        .unwrap();
    assert_eq!(page.messages.len(), 2);
    let bare = page.messages.iter().find(|m| m.uid == 1).unwrap();
    assert_eq!(bare.subject, "");
    assert_eq!(bare.snippet, "Hello");
}

#[tokio::test]
async fn a_malformed_header_field_section_is_refused_and_yields_no_rows() {
    let mut inbox = FolderData::new("INBOX", "INBOX", "\\HasNoChildren");
    inbox.add(&[], &simple("a@example.com", "One", "Body"));
    let fake = FakeConnector::new(vec![inbox]);
    fake.hostile(Hostile::MalformedHeaderFields);
    let outcome = engine_over(&fake)
        .headers_timed(&account(), "INBOX", None, 50)
        .await;
    let error = outcome.map(|(page, _)| page.messages.len()).unwrap_err();
    assert!(error.is_connection(), "{error:?}");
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

/// The NOOP commands the server has received.
fn noops(fake: &FakeConnector) -> usize {
    fake.log()
        .iter()
        .filter(|line| line.contains("NOOP"))
        .count()
}

#[tokio::test]
async fn an_idle_connection_gets_one_noop_after_four_minutes_and_the_noop_restarts_the_clock() {
    let fake = FakeConnector::new(standard_folders());
    let engine = engine_over(&fake);
    let account = account();
    engine.folders(&account).await.unwrap();
    let before = noops(&fake);
    assert!(!engine.keep_alive_at(&account.id, Instant::now()).await);
    assert_eq!(noops(&fake), before);
    let later = Instant::now() + KEEP_ALIVE_IDLE + Duration::from_secs(1);
    assert!(engine.keep_alive_at(&account.id, later).await);
    assert_eq!(noops(&fake), before + 1);
    assert!(
        !engine
            .keep_alive_at(&account.id, later + Duration::from_secs(60))
            .await
    );
    assert_eq!(noops(&fake), before + 1);
}

#[tokio::test]
async fn a_connection_in_use_is_never_waited_for_and_gets_no_noop() {
    let fake = FakeConnector::new(standard_folders());
    let engine = Arc::new(engine_over(&fake));
    let account = account();
    engine.folders(&account).await.unwrap();
    fake.latency(200);
    let busy = {
        let engine = engine.clone();
        let account = account.clone();
        tokio::spawn(async move { engine.folders(&account).await })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    let before = noops(&fake);
    let later = Instant::now() + KEEP_ALIVE_IDLE + Duration::from_secs(1);
    assert!(!engine.keep_alive_at(&account.id, later).await);
    assert_eq!(noops(&fake), before);
    busy.await.unwrap().unwrap();
}

#[tokio::test]
async fn a_dead_connection_is_dropped_and_the_next_command_connects_again() {
    let fake = FakeConnector::new(standard_folders());
    let engine = engine_over(&fake);
    let account = account();
    engine.folders(&account).await.unwrap();
    assert_eq!(fake.connections(), 1);
    fake.hang_up_all();
    let later = Instant::now() + KEEP_ALIVE_IDLE + Duration::from_secs(1);
    assert!(engine.keep_alive_at(&account.id, later).await);
    engine.folders(&account).await.unwrap();
    assert_eq!(fake.connections(), 2);
}

fn engine_over(fake: &Arc<FakeConnector>) -> MailEngine {
    let vault = Arc::new(MemoryVault::default());
    vault.set("acc-1", PASSWORD).unwrap();
    MailEngine::new(fake.clone(), vault, Arc::new(NoopSmtp))
}

/// The paths a first listing left without counts.
fn unknown(rows: &[Folder]) -> Vec<String> {
    rows.iter()
        .filter(|folder| !folder.counts_known)
        .map(|folder| folder.path.clone())
        .collect()
}

/// A first listing completed by `label_counts`, as the desktop shows it.
async fn listed_and_counted(engine: &MailEngine) -> Vec<Folder> {
    let mut rows = engine.folders(&account()).await.unwrap();
    let counts = engine
        .label_counts(&account(), &unknown(&rows))
        .await
        .unwrap();
    for counted in &counts {
        let folder = rows.iter_mut().find(|f| f.path == counted.path).unwrap();
        folder.apply_counts(counted);
    }
    rows
}

#[tokio::test]
async fn list_status_lists_fifty_folders_in_three_commands_with_identical_rows() {
    let plain = FakeConnector::new(fifty_folders());
    let expected = listed_and_counted(&engine_over(&plain)).await;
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

/// Ceiling for the first folder list on a server without `LIST-STATUS`
/// (T-403): `CAPABILITY`, `LOGIN`, `LIST` and one `STATUS` per folder with a role.
const FIRST_LIST_MAX_COMMANDS: usize = 12;

/// Folders that have a role and can be selected: the ones counted at once.
fn with_role(rows: &[Folder]) -> usize {
    rows.iter()
        .filter(|folder| folder.selectable && folder.role != FolderRole::Other)
        .count()
}

#[tokio::test]
async fn without_list_status_the_first_list_counts_only_folders_with_a_role() {
    let fake = FakeConnector::new(fifty_folders());
    let listed = engine_over(&fake).folders(&account()).await.unwrap();
    let log = fake.log();
    assert_eq!(listed.len(), 50);
    assert!(log.iter().all(|command| !command.contains("RETURN")));
    assert!(
        log.len() <= FIRST_LIST_MAX_COMMANDS,
        "commands={log:?} exceeded {FIRST_LIST_MAX_COMMANDS}"
    );
    let statuses = log.iter().filter(|c| c.starts_with("STATUS")).count();
    assert_eq!(statuses, with_role(&listed));
    let inbox = listed.iter().find(|folder| folder.path == "INBOX").unwrap();
    assert!(inbox.counts_known);
    assert_eq!((inbox.unread, inbox.total), (4, 7));
    // Labels come without counts and say so; nothing claims a zero count.
    let labels: Vec<&Folder> = listed
        .iter()
        .filter(|f| f.path.starts_with("Label/"))
        .collect();
    assert_eq!(labels.len(), 45);
    assert!(labels.iter().all(|label| !label.counts_known));
    // A folder that cannot be selected has no counts to wait for.
    let parent = listed.iter().find(|f| f.path == "[Gmail]").unwrap();
    assert!(parent.counts_known);
    eprintln!(
        "perf_budget first list without LIST-STATUS: commands={} statuses={statuses}",
        log.len()
    );
}

#[tokio::test]
async fn label_counts_fill_in_the_labels_later() {
    let fake = FakeConnector::new(fifty_folders());
    let engine = engine_over(&fake);
    let listed = engine.folders(&account()).await.unwrap();
    let paths = unknown(&listed);
    let before = fake.log().len();
    let counts = engine.label_counts(&account(), &paths).await.unwrap();
    assert_eq!(counts.len(), paths.len());
    assert_eq!(fake.log().len() - before, paths.len());
    assert_eq!(fake.connections(), 1);
    let ten = counts.iter().find(|c| c.path == "Label/10").unwrap();
    assert_eq!((ten.unread, ten.total, ten.uid_next), (1, 1, Some(2)));
    let eleven = counts.iter().find(|c| c.path == "Label/11").unwrap();
    assert_eq!((eleven.unread, eleven.total), (0, 0));
}

#[tokio::test]
async fn a_label_removed_between_the_list_and_the_counts_is_skipped() {
    let fake = FakeConnector::new(fifty_folders());
    let engine = engine_over(&fake);
    let listed = engine.folders(&account()).await.unwrap();
    let paths = unknown(&listed);
    fake.state
        .lock()
        .unwrap()
        .folders
        .retain(|f| f.name != "Label/12");
    let counts = engine.label_counts(&account(), &paths).await.unwrap();
    assert_eq!(counts.len(), paths.len() - 1);
    assert!(counts.iter().all(|c| c.path != "Label/12"));
}

#[tokio::test]
async fn label_counts_refuse_more_paths_than_an_account_may_have_folders() {
    let fake = FakeConnector::new(fifty_folders());
    let engine = engine_over(&fake);
    let paths: Vec<String> = (0..=MAX_FOLDERS).map(|i| format!("Label/{i}")).collect();
    assert_eq!(
        engine.label_counts(&account(), &paths).await,
        Err(MailError::InvalidInput)
    );
    assert!(fake.log().is_empty());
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
    assert_eq!(
        log.iter().filter(|c| c.starts_with("STATUS")).count(),
        with_role(&listed)
    );
    // The refusal kept the connection in step: no second login.
    assert_eq!(fake.connections(), 1);
}
