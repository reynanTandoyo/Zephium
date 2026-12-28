//! Fork-owned (T-711): Snooze. Snoozed messages move to the account's
//! "Snoozed" folder on the server and are remembered in the app setting
//! `mail.snoozed` (account, Message-ID, folder, time; see
//! `zephium_mail::snooze`). While Mail is on, one task moves due messages back
//! to the Inbox, unread, and reads the folder counts again so they arrive as
//! new mail. The app has to be running for a message to come back on time;
//! one that is late comes back at the next start.

use super::*;
use zephium_mail::snooze::{self, Snoozed};

/// App setting holding the snoozed messages, JSON, at most 60 KiB.
const SETTING_SNOOZED: &str = "mail.snoozed";
/// How often due messages are looked for.
const SNOOZE_CHECK: Duration = Duration::from_secs(30);
/// Messages brought back per pass.
const PER_PASS: usize = 20;

/// Serializes the read-modify-write of the snoozed list.
static SNOOZE_LOCK: Mutex<()> = Mutex::new(());

/// One message to snooze: its UID in the open folder and its Message-ID.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailSnoozeItemV1 {
    pub(crate) uid: u32,
    pub(crate) message_id: String,
}

/// A snoozed message as the frame shows it.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailSnoozedV1 {
    pub(crate) account: String,
    pub(crate) message_id: String,
    /// The folder it waits in.
    pub(crate) folder: String,
    /// When it comes back, Unix seconds.
    pub(crate) until: u32,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

fn stored() -> Vec<Snoozed> {
    use zephium_core::ports::store::Store;
    APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_SNOOZED))
        .map(|json| snooze::parse_snoozed(&json))
        .unwrap_or_default()
}

/// Changes the stored list under the lock; nothing is written when `change`
/// fails or the result is invalid.
fn update(change: impl FnOnce(&mut Vec<Snoozed>)) -> Result<(), MailError> {
    use zephium_core::ports::store::Store;
    let _guard = SNOOZE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = stored();
    change(&mut list);
    let json = snooze::serialize_snoozed(&list)?;
    if APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING_SNOOZED.to_owned(), json))
    {
        Ok(())
    } else {
        Err(MailError::Busy)
    }
}

/// A snooze time: at least a minute ahead and at most a year.
pub(super) fn until_ok(until: u32, now: i64) -> Option<i64> {
    let at = i64::from(until);
    (at >= now + 60 && at <= now + snooze::MAX_SNOOZE_AHEAD_SECS).then_some(at)
}

/// Snoozes messages of one folder until `until` (Unix seconds): they move to
/// the Snoozed folder, made when missing, and come back to the Inbox then.
/// Returns how many were snoozed. A message without a usable Message-ID, a
/// message already in Snoozed or a time out of range is refused.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_snooze(
    caller: WebviewWindow,
    account: String,
    folder: String,
    items: Vec<MailSnoozeItemV1>,
    until: u32,
) -> Reply<u32> {
    let _permit = gate(&caller, "mail_snooze")?;
    let app = caller.app_handle().clone();
    snooze_messages(&app, &account, &folder, &items, until)
        .await
        .map_err(Into::into)
}

/// The body of `mail_snooze`, shared with the AI tool; the caller has passed
/// its own admission.
pub(super) async fn snooze_messages(
    app: &tauri::AppHandle,
    account: &str,
    folder: &str,
    items: &[MailSnoozeItemV1],
    until: u32,
) -> Result<u32, MailError> {
    let outcome = async {
        let until = until_ok(until, now_secs()).ok_or(MailError::InvalidInput)?;
        if items.is_empty() || items.len() > snooze::MAX_SNOOZE_BATCH {
            return Err(MailError::InvalidInput);
        }
        let ids = items
            .iter()
            .map(|item| snooze::clean_message_id(&item.message_id))
            .collect::<Option<Vec<String>>>()
            .ok_or(MailError::InvalidInput)?;
        let account = load_account(account).await?;
        let waiting = runtime().engine.snoozed_folder(&account).await?;
        if waiting == folder {
            return Err(MailError::InvalidInput);
        }
        let uids: Vec<u32> = items.iter().map(|item| item.uid).collect();
        // Remembered first: a crash after the move still brings them back.
        let entries: Vec<Snoozed> = ids
            .into_iter()
            .map(|message_id| Snoozed {
                account: account.id.clone(),
                message_id,
                folder: waiting.clone(),
                until,
                attempts: 0,
            })
            .collect();
        let added = entries.clone();
        update(move |list| snooze::add(list, added))?;
        if let Err(error) = runtime()
            .engine
            .move_messages(&account, folder, &uids, &waiting)
            .await
        {
            let _ = update(|list| list.retain(|known| !entries.contains(known)));
            return Err(error);
        }
        let (id, path, gone) = (account.id.clone(), folder.to_owned(), uids.clone());
        let _ = db(move |cache| cache.remove_messages(&id, &path, &gone)).await;
        announce_removed(app, &account.id, folder);
        let _ = refresh_folders(app, &runtime(), &account).await;
        Ok(u32::try_from(uids.len()).unwrap_or(u32::MAX))
    }
    .await;
    log("snooze", outcome.is_ok());
    outcome
}

/// Every snoozed message, soonest first.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_snoozed(caller: WebviewWindow) -> Reply<Vec<MailSnoozedV1>> {
    let _permit = gate(&caller, "mail_snoozed")?;
    Ok(snoozed_list())
}

/// Every snoozed message, soonest first.
pub(super) fn snoozed_list() -> Vec<MailSnoozedV1> {
    let mut list = stored();
    list.sort_by_key(|entry| entry.until);
    list.into_iter()
        .map(|entry| MailSnoozedV1 {
            account: entry.account,
            message_id: entry.message_id,
            folder: entry.folder,
            until: u32::try_from(entry.until).unwrap_or(u32::MAX),
        })
        .collect()
}

/// Brings a snoozed message back to the Inbox now.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_unsnooze(
    caller: WebviewWindow,
    account: String,
    message_id: String,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_unsnooze")?;
    let app = caller.app_handle().clone();
    unsnooze_message(&app, &account, &message_id)
        .await
        .map_err(Into::into)
}

/// The body of `mail_unsnooze`, shared with the AI tool.
pub(super) async fn unsnooze_message(
    app: &tauri::AppHandle,
    account: &str,
    message_id: &str,
) -> Result<(), MailError> {
    let outcome = async {
        let message_id = snooze::clean_message_id(message_id).ok_or(MailError::InvalidInput)?;
        let entry = stored()
            .into_iter()
            .find(|entry| entry.account == account && entry.message_id == message_id)
            .ok_or(MailError::NotFound)?;
        bring_back(app, &entry).await
    }
    .await;
    log("unsnooze", outcome.is_ok());
    outcome
}

/// Moves one snoozed message back and forgets it; a message no longer in
/// Snoozed is forgotten too. A failure keeps it and waits longer.
async fn bring_back(app: &tauri::AppHandle, entry: &Snoozed) -> Result<(), MailError> {
    let outcome = async {
        let account = load_account(&entry.account).await?;
        runtime()
            .engine
            .unsnooze(&account, &entry.folder, &entry.message_id)
            .await?;
        announce_removed(app, &account.id, &entry.folder);
        let _ = refresh_folders(app, &runtime(), &account).await;
        Ok::<_, MailError>(())
    }
    .await;
    let (account, id) = (entry.account.clone(), entry.message_id.clone());
    match outcome {
        // An account that is gone takes its snoozed messages with it.
        Ok(()) | Err(MailError::NotFound) => {
            update(|list| list.retain(|known| known.account != account || known.message_id != id))?;
            outcome
        }
        Err(error) => {
            let retry = now_secs() + snooze::retry_after(entry.attempts);
            update(|list| {
                if let Some(known) = list
                    .iter_mut()
                    .find(|known| known.account == account && known.message_id == id)
                {
                    known.attempts = known.attempts.saturating_add(1);
                    known.until = retry;
                }
            })?;
            Err(error)
        }
    }
}

/// Brings due messages back while Mail is on, until shutdown.
pub(super) fn install(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if crate::calendar::wait_unless(WATCH_START_DELAY, || shutdown_started(&app)).await {
            return;
        }
        loop {
            if shutdown_started(&app) {
                break;
            }
            if enabled() {
                for entry in snooze::due(&stored(), now_secs())
                    .into_iter()
                    .take(PER_PASS)
                {
                    if shutdown_started(&app) || !enabled() {
                        break;
                    }
                    let ok = bring_back(&app, &entry).await.is_ok();
                    log("snooze_return", ok);
                }
            }
            tokio::time::sleep(SNOOZE_CHECK).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snooze_times_are_a_minute_to_a_year_ahead() {
        let now: i64 = 1_000_000;
        assert_eq!(until_ok(1_000_060, now), Some(1_000_060));
        assert_eq!(until_ok(1_000_059, now), None);
        assert_eq!(until_ok(999_000, now), None);
        let far = u32::try_from(now + snooze::MAX_SNOOZE_AHEAD_SECS + 1).unwrap();
        assert_eq!(until_ok(far, now), None);
    }
}
