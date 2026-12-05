//! Folder commands (create, rename, move) through the real engine against
//! the in-process fake server, including every refusal path.

mod fake_imap;

use std::sync::Arc;

use fake_imap::{standard_folders, FakeConnector, FolderData, PASSWORD};
use futures::future::BoxFuture;
use zephium_mail::auth::{AuthKind, Credential};
use zephium_mail::engine::{MailEngine, MAX_FOLDER_LEAF_CHARS};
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
