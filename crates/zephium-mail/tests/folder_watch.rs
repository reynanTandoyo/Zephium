mod fake_imap;

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Notify;

use zephium_mail::auth::{AuthKind, Credential};
use zephium_mail::engine::MailEngine;
use zephium_mail::error::{MailError, Result};
use zephium_mail::model::{Account, Endpoint, Security, WatchOutcome};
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

fn engine_and_server() -> (MailEngine, Arc<FakeConnector>) {
    let server = FakeConnector::new(standard_folders());
    let vault = Arc::new(MemoryVault::default());
    vault.set("acc-1", PASSWORD).unwrap();
    let engine = MailEngine::new(server.clone(), vault, Arc::new(NoopSmtp));
    (engine, server)
}

#[tokio::test]
async fn idle_on_a_user_folder_reports_new_mail_there() {
    let (engine, server) = engine_and_server();
    {
        let mut state = server.state.lock().unwrap();
        let archive = state
            .folders
            .iter_mut()
            .find(|folder| folder.name == "Archive")
            .unwrap();
        archive.add(&[], &simple("a@example.com", "New", "hello"));
    }
    let stop = Notify::new();
    let acct = account();
    let waiting = engine.watch_folder(&acct, "Archive", &stop);
    let trigger = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        server.idle.notify_one();
    };
    let (outcome, ()) = tokio::join!(waiting, trigger);
    assert_eq!(outcome.unwrap(), WatchOutcome::Changed);
}

#[tokio::test]
async fn idle_on_a_user_folder_returns_when_asked_to_stop() {
    let (engine, _server) = engine_and_server();
    let stop = Notify::new();
    let acct = account();
    let waiting = engine.watch_folder(&acct, "Archive", &stop);
    let stopper = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        stop.notify_one();
    };
    let (outcome, ()) = tokio::join!(waiting, stopper);
    assert_eq!(outcome.unwrap(), WatchOutcome::Stopped);
}

#[tokio::test]
async fn idle_on_a_folder_the_server_does_not_have_is_not_found() {
    let (engine, _server) = engine_and_server();
    let stop = Notify::new();
    let error = engine
        .watch_folder(&account(), "No Such Folder", &stop)
        .await
        .unwrap_err();
    assert_eq!(error, MailError::NotFound);
}
