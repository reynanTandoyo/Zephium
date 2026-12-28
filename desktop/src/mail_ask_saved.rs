//! Fork-owned: the Mail work behind the AI tools for saved searches and the check
//! for new mail (T-1361, `docs/fork-ai-tools.md`). A child module of `mail.rs`.
//! The commands `mail_saved_searches`, `mail_set_saved_searches` and `mail_sync`
//! keep their bodies in `mail.rs`; the functions here are the same bodies
//! without a window, so the commands and the Ask tools run the same code.

use super::*;
use zephium_mail::saved_search::MAX_SAVED_SEARCHES;

/// The admission of an AI call and the short, non-waiting permit, as
/// `mail_ask_folders::ask_permit` takes them.
fn ask_permit() -> Result<tokio::sync::SemaphorePermit<'static>, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)
}

/// The saved searches the store holds, in the person's order. An unreadable
/// list is empty, as `parse_searches` reads it.
fn stored_searches() -> Vec<MailSavedSearchV1> {
    use zephium_core::ports::store::Store;
    APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_SAVED_SEARCHES))
        .map(|json| zephium_mail::saved_search::parse_searches(&json))
        .unwrap_or_default()
        .into_iter()
        .map(MailSavedSearchV1::from)
        .collect()
}

/// Two names are the same when they differ in case or at the ends only.
fn same_name(stored: &str, wanted: &str) -> bool {
    stored.trim().to_lowercase() == wanted.trim().to_lowercase()
}

/// A new id for a saved search: `ai-` and eight random bytes in hex. Letters,
/// digits and `-` only, as `saved_search` requires.
fn new_search_id() -> Result<String, MailErrorV1> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|_| MailErrorV1::Internal)?;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("ai-{hex}"))
}

/// The saved searches, in the person's order: the body of `mail_saved_searches`.
pub(crate) async fn ask_saved_searches() -> Result<Vec<MailSavedSearchV1>, MailErrorV1> {
    let _permit = ask_permit()?;
    Ok(stored_searches())
}

/// Replaces the saved searches: the body of `mail_set_saved_searches`. A list
/// over 30 entries or 32 KiB, or a bad id or name, is refused whole.
pub(crate) async fn ask_set_saved_searches(
    searches: Vec<MailSavedSearchV1>,
) -> Result<(), MailErrorV1> {
    use zephium_core::ports::store::Store;
    let _permit = ask_permit()?;
    let outcome = (|| {
        if searches.len() > MAX_SAVED_SEARCHES {
            return Err(MailError::TooLarge);
        }
        let list: Vec<zephium_mail::saved_search::SavedSearch> =
            searches.into_iter().map(Into::into).collect();
        let json = zephium_mail::saved_search::serialize_searches(&list)?;
        let _guard = SAVED_SEARCHES_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if APP_STORE
            .get()
            .is_some_and(|store| store.set_app_setting(SETTING_SAVED_SEARCHES.to_owned(), json))
        {
            Ok(())
        } else {
            Err(MailError::Busy)
        }
    })();
    log("set_saved_searches", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Saves a search as a sidebar folder with a new id. Answers `false` and
/// changes nothing when a search of that name is saved already. The list is
/// written by `ask_set_saved_searches`, so its checks apply too.
pub(crate) async fn ask_saved_search_add(
    name: &str,
    query: &str,
    filter: MailSearchFilterV1,
    everywhere: bool,
) -> Result<bool, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    let mut list = stored_searches();
    if list.iter().any(|known| same_name(&known.name, name)) {
        return Ok(false);
    }
    if list.len() >= MAX_SAVED_SEARCHES {
        return Err(MailErrorV1::TooLarge);
    }
    list.push(MailSavedSearchV1 {
        id: new_search_id()?,
        name: name.to_owned(),
        query: query.to_owned(),
        filter,
        everywhere,
    });
    ask_set_saved_searches(list).await?;
    Ok(true)
}

/// How many saved searches have that name (names are compared without case).
pub(crate) async fn ask_saved_search_count(name: &str) -> Result<usize, MailErrorV1> {
    let searches = ask_saved_searches().await?;
    Ok(searches
        .iter()
        .filter(|known| same_name(&known.name, name))
        .count())
}

/// Removes every saved search of that name and answers how many went. Nothing
/// is written when none has the name. The mail itself is not touched.
pub(crate) async fn ask_saved_search_remove(name: &str) -> Result<usize, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    let mut list = stored_searches();
    let before = list.len();
    list.retain(|known| !same_name(&known.name, name));
    let removed = before - list.len();
    if removed > 0 {
        ask_set_saved_searches(list).await?;
    }
    Ok(removed)
}

/// The ids of every mail account, in the order `mail_accounts` lists them.
pub(crate) async fn ask_account_ids() -> Result<Vec<String>, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    let outcome = async {
        let records = db(|cache| cache.accounts()).await?;
        Ok::<_, MailError>(
            records
                .into_iter()
                .filter_map(account_from_record)
                .map(|account| account.id)
                .collect::<Vec<String>>(),
        )
    }
    .await;
    outcome.map_err(Into::into)
}

/// What `ask_check_new` did: accounts refreshed, accounts that could not be
/// refreshed, and folders with unread mail in the refreshed accounts.
#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct NewMailCheck {
    pub(crate) checked: usize,
    pub(crate) failed: usize,
    pub(crate) unread_folders: usize,
}

/// Refreshes folders and counts of one account from the server, restarts its
/// watcher and announces the change: the body of `mail_sync`. The answer is the
/// account's folder list, as the command gives it.
pub(crate) async fn ask_sync(
    app: &tauri::AppHandle,
    account: &str,
) -> Result<Vec<MailFolderV1>, MailErrorV1> {
    let _permit = ask_permit()?;
    let started = std::time::Instant::now();
    let outcome = async {
        let account = load_account(account).await?;
        let runtime = runtime();
        let live = refresh_folders(app, &runtime, &account).await?;
        // The server accepted the sign-in: the person's refresh also revives a
        // watcher that had stopped on a refusal.
        set_sign_in_failed(app, &runtime, &account.id, false);
        let _ = start_watcher(app, &runtime, &account.id, false);
        // The list comes first; label counts follow by event (T-404).
        spawn_label_counts(app, &runtime, &account, &live);
        Ok::<_, MailError>(live.iter().map(folder_out).collect())
    }
    .await;
    log_ms("sync", outcome.is_ok(), started);
    outcome.map_err(Into::into)
}

/// Refreshes one account, or every account when `account` is `None`, and counts
/// the folders that have unread mail. Accounts that fail are counted, not
/// fatal; the call fails only when none could be refreshed.
pub(crate) async fn ask_check_new(
    app: &tauri::AppHandle,
    account: Option<&str>,
) -> Result<NewMailCheck, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    let ids = match account {
        Some(id) => vec![id.to_owned()],
        None => ask_account_ids().await?,
    };
    let mut check = NewMailCheck::default();
    let mut first_error = None;
    for id in &ids {
        match ask_sync(app, id).await {
            Ok(folders) => {
                check.checked += 1;
                check.unread_folders += folders.iter().filter(|folder| folder.unread > 0).count();
            }
            Err(error) => {
                check.failed += 1;
                first_error.get_or_insert(error);
            }
        }
    }
    match first_error {
        Some(error) if check.checked == 0 => Err(error),
        _ => Ok(check),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_same_without_case_or_ends() {
        assert!(same_name(" Unread Work ", "unread work"));
        assert!(!same_name("Unread", "Unread work"));
    }

    #[test]
    fn new_ids_are_letters_digits_and_dashes() {
        let id = new_search_id().unwrap();
        assert!(id.starts_with("ai-"));
        assert_eq!(id.len(), 3 + 16);
        assert!(id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }
}
