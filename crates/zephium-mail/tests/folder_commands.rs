//! Folder commands (create, rename, move) through the real engine against
//! the in-process fake server, including every refusal path.

mod fake_imap;

use std::sync::Arc;

use fake_imap::{standard_folders, FakeConnector, FolderData, PASSWORD};
use futures::future::BoxFuture;
use zephium_mail::auth::{AuthKind, Credential};
use zephium_mail::engine::{DeleteImpact, MailEngine, MAX_FOLDER_LEAF_CHARS, MAX_SOURCE_BYTES};
use zephium_mail::error::{MailError, Result};
use zephium_mail::model::{Account, Endpoint, Security};
use zephium_mail::smtp::{Composed, SmtpSender};
use zephium_mail::vault::{MemoryVault, PasswordVault};

struct NoSmtp;

impl SmtpSender for NoSmtp {
    fn send<'a>(
        &'a self,
        _e: &'a Endpoint,
        _u: &'a str,
        _c: &'a Credential,
        _m: &'a Composed,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Err(MailError::Internal) })
    }
    fn check<'a>(
        &'a self,
        _e: &'a Endpoint,
        _u: &'a str,
        _c: &'a Credential,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
}

fn account() -> Account {
    let endpoint = |port| Endpoint {
        host: "mail.example.com".into(),
        port,
        security: Security::Tls,
    };
    Account {
        id: "acc-1".into(),
        display_name: "Me".into(),
        email: "me@example.com".into(),
        imap: endpoint(993),
        smtp: endpoint(465),
        username: "me".into(),
        colour: "#112233".into(),
        signature: String::new(),
        save_sent_copy: false,
        auth: AuthKind::Password,
    }
}

fn rig_with(folders: Vec<FolderData>) -> (MailEngine, Arc<FakeConnector>) {
    let server = FakeConnector::new(folders);
    let vault = Arc::new(MemoryVault::default());
    vault.set("acc-1", PASSWORD).unwrap();
    let engine = MailEngine::new(server.clone(), vault, Arc::new(NoSmtp));
    (engine, server)
}

fn rig() -> (MailEngine, Arc<FakeConnector>) {
    rig_with(standard_folders())
}

async fn paths(engine: &MailEngine) -> Vec<String> {
    engine
        .folders(&account())
        .await
        .unwrap()
        .into_iter()
        .map(|folder| folder.path)
        .collect()
}

/// How many commands with this verb reached the server.
fn sent(server: &FakeConnector, verb: &str) -> usize {
    server
        .log()
        .iter()
        .filter(|line| {
            line.split(' ')
                .next()
                .is_some_and(|v| v.eq_ignore_ascii_case(verb))
        })
        .count()
}

#[tokio::test]
async fn creates_a_top_level_folder() {
    let (engine, server) = rig();
    let path = engine
        .create_folder(&account(), None, "  Receipts  ")
        .await
        .unwrap();
    assert_eq!(path, "Receipts");
    assert!(paths(&engine).await.contains(&"Receipts".to_owned()));
    assert_eq!(sent(&server, "CREATE"), 1);
}

#[tokio::test]
async fn creates_a_subfolder_under_its_parent() {
    let (engine, _server) = rig();
    let path = engine
        .create_folder(&account(), Some("Projects"), "Alpha")
        .await
        .unwrap();
    assert_eq!(path, "Projects/Alpha");
    assert!(paths(&engine).await.contains(&"Projects/Alpha".to_owned()));
}

#[tokio::test]
async fn names_go_over_the_wire_in_modified_utf7() {
    let (engine, server) = rig();
    let path = engine
        .create_folder(&account(), None, "Rechnungen für 2024")
        .await
        .unwrap();
    assert_eq!(path, "Rechnungen für 2024");
    assert!(server
        .wires()
        .contains(&"Rechnungen f&APw-r 2024".to_owned()));
    assert!(paths(&engine).await.contains(&path));
}

#[tokio::test]
async fn renames_a_folder() {
    let (engine, server) = rig();
    engine.create_folder(&account(), None, "Old").await.unwrap();
    let path = engine
        .rename_folder(&account(), "Old", None, "New")
        .await
        .unwrap();
    assert_eq!(path, "New");
    let listed = paths(&engine).await;
    assert!(listed.contains(&"New".to_owned()));
    assert!(!listed.contains(&"Old".to_owned()));
    assert_eq!(sent(&server, "RENAME"), 1);
}

#[tokio::test]
async fn moves_a_folder_with_its_children_to_another_parent() {
    let (engine, _server) = rig();
    let a = account();
    engine.create_folder(&a, None, "Clients").await.unwrap();
    engine
        .create_folder(&a, Some("Projects"), "Alpha")
        .await
        .unwrap();
    engine
        .create_folder(&a, Some("Projects/Alpha"), "Docs")
        .await
        .unwrap();
    let path = engine
        .rename_folder(&a, "Projects/Alpha", Some("Clients"), "Alpha")
        .await
        .unwrap();
    assert_eq!(path, "Clients/Alpha");
    let listed = paths(&engine).await;
    assert!(listed.contains(&"Clients/Alpha".to_owned()));
    assert!(listed.contains(&"Clients/Alpha/Docs".to_owned()));
    assert!(!listed.iter().any(|p| p.starts_with("Projects/Alpha")));

    // Back to the top level, under a new name.
    let path = engine
        .rename_folder(&a, "Clients/Alpha", None, "Beta")
        .await
        .unwrap();
    assert_eq!(path, "Beta");
    assert!(paths(&engine).await.contains(&"Beta/Docs".to_owned()));
}

#[tokio::test]
async fn an_unchanged_name_sends_nothing() {
    let (engine, server) = rig();
    engine
        .create_folder(&account(), None, "Same")
        .await
        .unwrap();
    let path = engine
        .rename_folder(&account(), "Same", None, "Same")
        .await
        .unwrap();
    assert_eq!(path, "Same");
    assert_eq!(sent(&server, "RENAME"), 0);
}

#[tokio::test]
async fn invalid_names_are_refused_before_any_command() {
    let (engine, server) = rig();
    let a = account();
    let too_long = "a".repeat(MAX_FOLDER_LEAF_CHARS + 1);
    for bad in [
        "",
        "   ",
        too_long.as_str(),
        "a\u{7}b",
        "line\nbreak",
        "a/b",
    ] {
        assert_eq!(
            engine.create_folder(&a, None, bad).await,
            Err(MailError::InvalidInput),
            "create {bad:?}"
        );
        assert_eq!(
            engine
                .create_folder(&a, Some("Projects"), bad)
                .await
                .map(|_| ()),
            Err(MailError::InvalidInput),
            "create below {bad:?}"
        );
    }
    engine.create_folder(&a, None, "Mine").await.unwrap();
    for bad in ["", too_long.as_str(), "x\u{1b}y", "x/y"] {
        assert_eq!(
            engine.rename_folder(&a, "Mine", None, bad).await,
            Err(MailError::InvalidInput),
            "rename {bad:?}"
        );
    }
    assert_eq!(sent(&server, "CREATE"), 1);
    assert_eq!(sent(&server, "RENAME"), 0);
    // The longest allowed level still works.
    let longest = "b".repeat(MAX_FOLDER_LEAF_CHARS);
    assert_eq!(
        engine.create_folder(&a, None, &longest).await.unwrap(),
        longest
    );
}

#[tokio::test]
async fn protected_folders_are_never_renamed_or_moved() {
    let mut folders = standard_folders();
    folders.push(FolderData::new(
        "[Gmail]",
        "[Gmail]",
        "\\Noselect \\HasChildren",
    ));
    folders.push(FolderData::new(
        "[Gmail]/Spam",
        "[Gmail]/Spam",
        "\\HasNoChildren \\Junk",
    ));
    let (engine, server) = rig_with(folders);
    let a = account();
    engine.create_folder(&a, None, "Clients").await.unwrap();
    for path in [
        "INBOX",
        "Sent Items",
        "Trash",
        "Archive",
        "Entwürfe",
        "[Gmail]/Spam",
    ] {
        assert_eq!(
            engine.rename_folder(&a, path, None, "Renamed").await,
            Err(MailError::InvalidInput),
            "rename {path}"
        );
        assert_eq!(
            engine
                .rename_folder(&a, path, Some("Clients"), "Moved")
                .await,
            Err(MailError::InvalidInput),
            "move {path}"
        );
    }
    // A folder that holds a special-use folder stays where it is too.
    assert_eq!(
        engine.rename_folder(&a, "[Gmail]", None, "Google").await,
        Err(MailError::InvalidInput)
    );
    assert_eq!(sent(&server, "RENAME"), 0);
}

#[tokio::test]
async fn a_folder_never_moves_into_itself_or_below_it() {
    let (engine, server) = rig();
    let a = account();
    engine.create_folder(&a, None, "Top").await.unwrap();
    engine
        .create_folder(&a, Some("Top"), "Child")
        .await
        .unwrap();
    engine.create_folder(&a, None, "TopX").await.unwrap();
    for parent in ["Top", "Top/Child"] {
        assert_eq!(
            engine.rename_folder(&a, "Top", Some(parent), "Top").await,
            Err(MailError::InvalidInput),
            "into {parent}"
        );
    }
    assert_eq!(sent(&server, "RENAME"), 0);
    // A sibling whose name only starts the same is a valid target.
    assert_eq!(
        engine
            .rename_folder(&a, "Top", Some("TopX"), "Top")
            .await
            .unwrap(),
        "TopX/Top"
    );
}

#[tokio::test]
async fn missing_folders_are_not_found() {
    let (engine, server) = rig();
    let a = account();
    assert_eq!(
        engine.create_folder(&a, Some("Nope"), "Child").await,
        Err(MailError::NotFound)
    );
    assert_eq!(
        engine.rename_folder(&a, "Nope", None, "X").await,
        Err(MailError::NotFound)
    );
    engine.create_folder(&a, None, "Mine").await.unwrap();
    assert_eq!(
        engine.rename_folder(&a, "Mine", Some("Nope"), "Mine").await,
        Err(MailError::NotFound)
    );
    assert_eq!(sent(&server, "RENAME"), 0);
}

#[tokio::test]
async fn a_server_refusal_is_server_rejected() {
    let (engine, server) = rig();
    let a = account();
    // A name the server already has.
    assert_eq!(
        engine.create_folder(&a, None, "Archive").await,
        Err(MailError::ServerRejected)
    );
    engine.create_folder(&a, None, "Mine").await.unwrap();
    server.refuse("CREATE");
    assert_eq!(
        engine.create_folder(&a, None, "Other").await,
        Err(MailError::ServerRejected)
    );
    server.refuse("RENAME");
    assert_eq!(
        engine.rename_folder(&a, "Mine", None, "Yours").await,
        Err(MailError::ServerRejected)
    );
    assert!(paths(&engine).await.contains(&"Mine".to_owned()));
}

// --- Delete (T-350) ---------------------------------------------------------

fn add_messages(server: &FakeConnector, wire: &str, count: usize) {
    let mut state = server.state.lock().unwrap();
    let folder = state.folders.iter_mut().find(|f| f.wire == wire).unwrap();
    for n in 0..count {
        folder.add(
            &[],
            &fake_imap::simple("a@example.com", &format!("m{n}"), "x"),
        );
    }
}

/// The folders named by `DELETE` commands, in the order they were sent.
fn deleted(server: &FakeConnector) -> Vec<String> {
    server
        .log()
        .iter()
        .filter_map(|line| line.strip_prefix("DELETE "))
        .map(|name| name.trim_matches('"').to_owned())
        .collect()
}

#[tokio::test]
async fn deletes_a_user_folder() {
    let (engine, server) = rig();
    let a = account();
    engine.create_folder(&a, None, "Old").await.unwrap();
    add_messages(&server, "Old", 2);
    engine.delete_folder(&a, "Old", false).await.unwrap();
    assert!(!paths(&engine).await.contains(&"Old".to_owned()));
    assert_eq!(deleted(&server), ["Old"]);
}

#[tokio::test]
async fn system_folders_are_refused_before_any_delete() {
    let mut folders = standard_folders();
    folders.push(FolderData::new(
        "[Gmail]",
        "[Gmail]",
        "\\Noselect \\HasChildren",
    ));
    folders.push(FolderData::new(
        "[Gmail]/Spam",
        "[Gmail]/Spam",
        "\\HasNoChildren \\Junk",
    ));
    let (engine, server) = rig_with(folders);
    let a = account();
    for path in [
        "INBOX",
        "Trash",
        "Sent Items",
        "Archive",
        "Entwürfe",
        "[Gmail]/Spam",
    ] {
        for with_subfolders in [false, true] {
            assert_eq!(
                engine.delete_folder(&a, path, with_subfolders).await,
                Err(MailError::InvalidInput),
                "delete {path}"
            );
        }
        assert_eq!(
            engine.delete_impact(&a, path).await,
            Err(MailError::InvalidInput)
        );
    }
    // A folder holding a special-use folder would take it along: refused.
    assert_eq!(
        engine.delete_folder(&a, "[Gmail]", true).await,
        Err(MailError::InvalidInput)
    );
    assert!(deleted(&server).is_empty());
}

#[tokio::test]
async fn missing_or_malformed_paths_send_no_delete() {
    let (engine, server) = rig();
    let a = account();
    let too_long = "a".repeat(MAX_FOLDER_LEAF_CHARS + 1);
    for path in ["", "Nope", too_long.as_str(), "a\u{7}b", "Projects/Nope"] {
        assert_eq!(
            engine.delete_folder(&a, path, true).await,
            Err(MailError::NotFound),
            "delete {path:?}"
        );
        assert_eq!(
            engine.delete_impact(&a, path).await,
            Err(MailError::NotFound)
        );
    }
    assert!(deleted(&server).is_empty());
}

#[tokio::test]
async fn impact_counts_messages_and_subfolders() {
    let (engine, server) = rig();
    let a = account();
    engine.create_folder(&a, None, "Box").await.unwrap();
    engine.create_folder(&a, Some("Box"), "A").await.unwrap();
    engine.create_folder(&a, Some("Box/A"), "B").await.unwrap();
    engine.create_folder(&a, None, "BoxX").await.unwrap();
    add_messages(&server, "Box", 2);
    add_messages(&server, "Box/A", 1);
    add_messages(&server, "Box/A/B", 4);
    add_messages(&server, "BoxX", 9);
    assert_eq!(
        engine.delete_impact(&a, "Box").await.unwrap(),
        DeleteImpact {
            messages: 7,
            subfolders: 2
        }
    );
    assert_eq!(
        engine.delete_impact(&a, "Box/A/B").await.unwrap(),
        DeleteImpact {
            messages: 4,
            subfolders: 0
        }
    );
    // A folder that cannot hold messages counts none of its own.
    assert_eq!(
        engine.delete_impact(&a, "Projects").await.unwrap(),
        DeleteImpact::default()
    );
}

#[tokio::test]
async fn subfolders_go_only_when_asked_and_deepest_first() {
    let (engine, server) = rig();
    let a = account();
    engine.create_folder(&a, None, "Box").await.unwrap();
    engine.create_folder(&a, Some("Box"), "A").await.unwrap();
    engine.create_folder(&a, Some("Box/A"), "B").await.unwrap();
    engine.create_folder(&a, None, "BoxX").await.unwrap();
    assert_eq!(
        engine.delete_folder(&a, "Box", false).await,
        Err(MailError::InvalidInput)
    );
    assert!(deleted(&server).is_empty());

    engine.delete_folder(&a, "Box", true).await.unwrap();
    assert_eq!(deleted(&server), ["Box/A/B", "Box/A", "Box"]);
    let listed = paths(&engine).await;
    assert!(!listed.iter().any(|p| p == "Box" || p.starts_with("Box/")));
    assert!(
        listed.contains(&"BoxX".to_owned()),
        "a sibling with the same prefix stays"
    );
}

#[tokio::test]
async fn a_refused_delete_is_server_rejected() {
    let (engine, server) = rig();
    let a = account();
    engine.create_folder(&a, None, "Full").await.unwrap();
    add_messages(&server, "Full", 3);
    server.hostile(fake_imap::Hostile::RefuseNonEmptyDelete);
    assert_eq!(
        engine.delete_folder(&a, "Full", false).await,
        Err(MailError::ServerRejected)
    );
    server.hostile(fake_imap::Hostile::None);
    server.refuse("DELETE");
    assert_eq!(
        engine.delete_folder(&a, "Full", false).await,
        Err(MailError::ServerRejected)
    );
    assert!(paths(&engine).await.contains(&"Full".to_owned()));
}

// --- Mark read and empty (T-351) ----------------------------------------------

fn add_flagged(server: &FakeConnector, wire: &str, count: usize, seen: bool) {
    let mut state = server.state.lock().unwrap();
    let folder = state.folders.iter_mut().find(|f| f.wire == wire).unwrap();
    let flags: &[&str] = if seen { &["\\Seen"] } else { &[] };
    for n in 0..count {
        folder.add(
            flags,
            &fake_imap::simple("a@example.com", &format!("m{n}"), "x"),
        );
    }
}

fn held(server: &FakeConnector, wire: &str) -> usize {
    let state = server.state.lock().unwrap();
    state
        .folders
        .iter()
        .find(|f| f.wire == wire)
        .unwrap()
        .msgs
        .len()
}

/// How many logged commands start with `prefix` (e.g. `UID STORE`).
fn commands(server: &FakeConnector, prefix: &str) -> usize {
    server
        .log()
        .iter()
        .filter(|line| line.to_ascii_uppercase().starts_with(prefix))
        .count()
}

async fn unread_of(engine: &MailEngine, path: &str) -> u32 {
    engine
        .folders(&account())
        .await
        .unwrap()
        .into_iter()
        .find(|folder| folder.path == path)
        .unwrap()
        .unread
}

#[tokio::test]
async fn mark_folder_read_clears_the_unread_count() {
    let (engine, server) = rig();
    add_flagged(&server, "INBOX", 3, false);
    add_flagged(&server, "INBOX", 2, true);
    assert_eq!(unread_of(&engine, "INBOX").await, 3);
    assert_eq!(
        engine.mark_folder_read(&account(), "INBOX").await.unwrap(),
        3
    );
    assert_eq!(unread_of(&engine, "INBOX").await, 0);
    // Nothing unread: nothing stored.
    let before = commands(&server, "UID STORE");
    assert_eq!(
        engine.mark_folder_read(&account(), "INBOX").await.unwrap(),
        0
    );
    assert_eq!(commands(&server, "UID STORE"), before);
}

#[tokio::test]
async fn empty_trash_and_junk_remove_every_message() {
    let mut folders = standard_folders();
    folders.push(FolderData::new("Spam", "Spam", "\\HasNoChildren \\Junk"));
    let (engine, server) = rig_with(folders);
    let a = account();
    add_flagged(&server, "Trash", 4, false);
    add_flagged(&server, "Spam", 2, true);
    assert_eq!(engine.empty_folder(&a, "Trash", 4).await.unwrap(), 4);
    assert_eq!(held(&server, "Trash"), 0);
    assert_eq!(engine.empty_folder(&a, "Spam", 2).await.unwrap(), 2);
    assert_eq!(held(&server, "Spam"), 0);
    // An empty Trash empties to nothing without error.
    assert_eq!(engine.empty_folder(&a, "Trash", 0).await.unwrap(), 0);
}

#[tokio::test]
async fn only_server_marked_trash_or_junk_is_emptied() {
    let mut folders: Vec<FolderData> = standard_folders()
        .into_iter()
        .filter(|f| f.wire != "Trash")
        .collect();
    // Trash by its German name only, without the \Trash attribute.
    folders.push(FolderData::new(
        "Papierkorb",
        "Papierkorb",
        "\\HasNoChildren",
    ));
    let (engine, server) = rig_with(folders);
    let a = account();
    engine.create_folder(&a, None, "Mine").await.unwrap();
    for wire in ["INBOX", "Archive", "Mine", "Papierkorb", "Sent Items"] {
        add_flagged(&server, wire, 2, false);
    }
    // The name alone makes it Trash for display, never for emptying.
    let papierkorb = engine
        .folders(&a)
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.path == "Papierkorb")
        .unwrap();
    assert_eq!(papierkorb.role, zephium_mail::model::FolderRole::Trash);
    assert!(!papierkorb.special_use);
    for path in [
        "INBOX",
        "Archive",
        "Mine",
        "Papierkorb",
        "Sent Items",
        "Projects",
    ] {
        assert_eq!(
            engine.empty_folder(&a, path, 2).await,
            Err(MailError::InvalidInput),
            "empty {path}"
        );
        assert_eq!(
            held(&server, path).min(2),
            if path == "Projects" { 0 } else { 2 }
        );
    }
    assert_eq!(
        engine.empty_folder(&a, "Nope", 0).await,
        Err(MailError::NotFound)
    );
    assert_eq!(commands(&server, "UID STORE"), 0);
    assert_eq!(commands(&server, "UID EXPUNGE"), 0);
}

#[tokio::test]
async fn a_changed_count_empties_nothing() {
    let (engine, server) = rig();
    add_flagged(&server, "Trash", 4, false);
    for wrong in [0, 3, 5] {
        assert_eq!(
            engine.empty_folder(&account(), "Trash", wrong).await,
            Err(MailError::InvalidInput)
        );
    }
    assert_eq!(held(&server, "Trash"), 4);
    assert_eq!(commands(&server, "UID STORE"), 0);
}

#[tokio::test]
async fn a_large_folder_is_changed_in_chunks() {
    let (engine, server) = rig();
    add_flagged(&server, "INBOX", 1200, false);
    add_flagged(&server, "Trash", 1200, true);
    assert_eq!(
        engine.mark_folder_read(&account(), "INBOX").await.unwrap(),
        1200
    );
    assert_eq!(commands(&server, "UID STORE"), 3);
    assert_eq!(unread_of(&engine, "INBOX").await, 0);

    assert_eq!(
        engine
            .empty_folder(&account(), "Trash", 1200)
            .await
            .unwrap(),
        1200
    );
    assert_eq!(commands(&server, "UID STORE"), 6);
    assert_eq!(commands(&server, "UID EXPUNGE"), 3);
    assert_eq!(held(&server, "Trash"), 0);
}

#[tokio::test]
async fn malformed_folder_names_and_server_refusals() {
    let (engine, server) = rig();
    let a = account();
    let too_long = "a".repeat(600);
    for bad in ["", "a\u{7}b", too_long.as_str()] {
        assert_eq!(
            engine.mark_folder_read(&a, bad).await,
            Err(MailError::InvalidInput),
            "mark {bad:?}"
        );
    }
    assert_eq!(
        engine.mark_folder_read(&a, "Nope").await,
        Err(MailError::NotFound)
    );
    add_flagged(&server, "INBOX", 2, false);
    add_flagged(&server, "Trash", 2, false);
    server.refuse("UID");
    assert_eq!(
        engine.mark_folder_read(&a, "INBOX").await,
        Err(MailError::ServerRejected)
    );
    assert_eq!(
        engine.empty_folder(&a, "Trash", 2).await,
        Err(MailError::ServerRejected)
    );
    assert_eq!(held(&server, "Trash"), 2);
}

#[tokio::test]
async fn a_search_refused_after_its_hits_changes_nothing() {
    // T-525: the hits a server lists before a tagged NO or BAD are not an
    // answer, so no flag is stored and nothing is expunged.
    let (engine, server) = rig();
    let a = account();
    add_flagged(&server, "INBOX", 2, false);
    add_flagged(&server, "Trash", 2, false);
    for (mode, error) in [
        (fake_imap::Hostile::SearchNo, MailError::ServerRejected),
        (fake_imap::Hostile::SearchBad, MailError::Protocol),
    ] {
        server.hostile(mode);
        assert_eq!(engine.mark_folder_read(&a, "INBOX").await, Err(error));
        assert_eq!(engine.empty_folder(&a, "Trash", 2).await, Err(error));
    }
    assert_eq!(commands(&server, "UID STORE"), 0);
    assert_eq!(commands(&server, "UID EXPUNGE"), 0);
    assert_eq!(held(&server, "Trash"), 2);
    server.hostile(fake_imap::Hostile::None);
    assert_eq!(engine.mark_folder_read(&a, "INBOX").await, Ok(2));
}

// --- Copy and view source (T-352) ----------------------------------------------

fn add_raw(server: &FakeConnector, wire: &str, raw: &[u8]) -> u32 {
    let mut state = server.state.lock().unwrap();
    let folder = state.folders.iter_mut().find(|f| f.wire == wire).unwrap();
    folder.add(&["\\Seen"], raw)
}

#[tokio::test]
async fn copy_keeps_the_original_and_adds_one_in_the_destination() {
    let (engine, server) = rig();
    let uid = add_raw(
        &server,
        "INBOX",
        &fake_imap::simple("a@example.com", "Keep", "x"),
    );
    engine
        .copy_messages(&account(), "INBOX", &[uid], "Archive")
        .await
        .unwrap();
    assert_eq!(held(&server, "INBOX"), 1);
    assert_eq!(held(&server, "Archive"), 1);
    assert_eq!(commands(&server, "UID COPY"), 1);
}

#[tokio::test]
async fn copy_refusals() {
    let (engine, server) = rig();
    let a = account();
    let uid = add_raw(
        &server,
        "INBOX",
        &fake_imap::simple("a@example.com", "Keep", "x"),
    );
    let too_long = "a".repeat(600);
    for bad in ["", "a\u{7}b", too_long.as_str(), "INBOX"] {
        assert_eq!(
            engine.copy_messages(&a, "INBOX", &[uid], bad).await,
            Err(MailError::InvalidInput),
            "copy to {bad:?}"
        );
    }
    assert_eq!(
        engine.copy_messages(&a, "INBOX", &[], "Archive").await,
        Err(MailError::InvalidInput)
    );
    assert_eq!(
        engine.copy_messages(&a, "INBOX", &[0], "Archive").await,
        Err(MailError::InvalidInput)
    );
    assert_eq!(commands(&server, "UID COPY"), 0);
    // A destination the server does not have.
    assert_eq!(
        engine.copy_messages(&a, "INBOX", &[uid], "Nope").await,
        Err(MailError::ServerRejected)
    );
    assert_eq!(held(&server, "INBOX"), 1);
}

#[tokio::test]
async fn raw_source_returns_the_message_text() {
    let (engine, server) = rig();
    let raw = fake_imap::simple("Ann <ann@example.com>", "Hello", "Body line");
    let uid = add_raw(&server, "INBOX", &raw);
    let (text, cut) = engine.raw_source(&account(), "INBOX", uid).await.unwrap();
    assert!(!cut);
    assert_eq!(text.as_bytes(), raw.as_slice());
    assert!(text.contains("Subject: Hello\r\n"));
}

#[tokio::test]
async fn raw_source_is_cut_and_flagged_and_replaces_invalid_bytes() {
    let (engine, server) = rig();
    let mut raw = b"Subject: Big\r\n\r\n".to_vec();
    raw.extend_from_slice(&[0xFF, 0xFE]);
    raw.extend(std::iter::repeat_n(b'x', MAX_SOURCE_BYTES + 4096));
    let uid = add_raw(&server, "INBOX", &raw);
    let (text, cut) = engine.raw_source(&account(), "INBOX", uid).await.unwrap();
    assert!(cut);
    assert!(text.starts_with("Subject: Big\r\n\r\n\u{FFFD}\u{FFFD}x"));
    assert!(text.len() <= MAX_SOURCE_BYTES + 4, "{}", text.len());
}

#[tokio::test]
async fn raw_source_of_a_missing_message_is_not_found() {
    let (engine, server) = rig();
    add_raw(
        &server,
        "INBOX",
        &fake_imap::simple("a@example.com", "One", "x"),
    );
    let a = account();
    assert_eq!(
        engine.raw_source(&a, "INBOX", 99).await,
        Err(MailError::NotFound)
    );
    assert_eq!(
        engine.raw_source(&a, "INBOX", 0).await,
        Err(MailError::InvalidInput)
    );
    assert_eq!(
        engine.raw_source(&a, "Nope", 1).await,
        Err(MailError::NotFound)
    );
}
