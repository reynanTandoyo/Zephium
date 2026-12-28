//! Fork-owned: the Mail work behind the AI tools for folders
//! (`docs/fork-ai-tools.md`). A child module of `mail.rs`. The folder commands
//! (`mail_create_folder`, `mail_rename_folder`, `mail_mark_folder_read`,
//! `mail_folder_delete_impact`, `mail_delete_folder`) and the Ask tools
//! `mail_folder_*` call the same functions here, so both ways have the same
//! checks and the same refresh of the saved folder list.

use super::*;

/// The admission of an AI call and the short, non-waiting permit, as
/// `ask_tools::permit` takes them. Kept here, not reused, because `ask_tools`
/// exists only with the `work-product` feature and the commands need these
/// functions in every build.
fn ask_permit() -> Result<tokio::sync::SemaphorePermit<'static>, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)
}

/// Creates a folder at the top level or under `parent`; returns its path. The
/// saved folder list is read again before the answer, so a move that follows
/// finds the new folder.
pub(crate) async fn ask_create_folder(
    app: &tauri::AppHandle,
    account: &str,
    parent: Option<&str>,
    name: &str,
) -> Result<String, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        folder_name_input(name)?;
        if let Some(parent) = parent {
            folder_path_input(parent)?;
        }
        let account = load_account(account).await?;
        let path = runtime()
            .engine
            .create_folder(&account, parent, name)
            .await?;
        folders_changed(app, &account).await;
        Ok::<_, MailError>(path)
    }
    .await;
    log("create_folder", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Renames a folder and puts it under `new_parent` (`None` is the top level);
/// returns its new path. INBOX and special-use folders are refused. The saved
/// folder list is read again before the answer.
pub(crate) async fn ask_rename_folder(
    app: &tauri::AppHandle,
    account: &str,
    path: &str,
    new_parent: Option<&str>,
    new_name: &str,
) -> Result<String, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        folder_path_input(path)?;
        folder_name_input(new_name)?;
        if let Some(parent) = new_parent {
            folder_path_input(parent)?;
        }
        let account = load_account(account).await?;
        let renamed = runtime()
            .engine
            .rename_folder(&account, path, new_parent, new_name)
            .await?;
        folders_changed(app, &account).await;
        Ok::<_, MailError>(renamed)
    }
    .await;
    log("rename_folder", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Marks every message of a folder read; returns how many changed.
pub(crate) async fn ask_mark_folder_read(
    app: &tauri::AppHandle,
    account: &str,
    folder: &str,
) -> Result<u32, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        folder_path_input(folder)?;
        let account = load_account(account).await?;
        let changed = runtime().engine.mark_folder_read(&account, folder).await?;
        let runtime = runtime();
        let _ = refresh_folders(app, &runtime, &account).await;
        // The cached rows still say unread: the open list is read again.
        announce_removed(app, &account.id, folder);
        Ok::<_, MailError>(changed)
    }
    .await;
    log("mark_folder_read", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// What deleting a folder would take: its messages and its subfolders, as the
/// server counts them (the messages of the subfolders included).
pub(crate) async fn ask_folder_impact(
    account: &str,
    path: &str,
) -> Result<MailDeleteImpactV1, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        folder_path_input(path)?;
        let account = load_account(account).await?;
        let impact = runtime().engine.delete_impact(&account, path).await?;
        Ok::<_, MailError>(MailDeleteImpactV1 {
            messages: impact.messages,
            subfolders: impact.subfolders,
        })
    }
    .await;
    log("folder_delete_impact", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Deletes a user folder with its messages; one with subfolders only when
/// `with_subfolders`. INBOX and special-use folders are refused by the engine
/// before anything is sent. The saved folder list is read again before the answer.
pub(crate) async fn ask_delete_folder(
    app: &tauri::AppHandle,
    account: &str,
    path: &str,
    with_subfolders: bool,
) -> Result<(), MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        folder_path_input(path)?;
        let account = load_account(account).await?;
        runtime()
            .engine
            .delete_folder(&account, path, with_subfolders)
            .await?;
        folders_changed(app, &account).await;
        Ok::<_, MailError>(())
    }
    .await;
    log("delete_folder", outcome.is_ok());
    outcome.map_err(Into::into)
}
