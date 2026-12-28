//! Fork-owned: the Mail work behind the AI tools for snooze and send later
//! (`docs/fork-ai-tools.md`). A child module of `mail.rs`. The commands of
//! `mail_snooze.rs` and the Ask tools call the same functions there.

use super::scheduled::{
    cancel_scheduled_message, listed, reschedule_message, scheduled_list, MailScheduledV1,
};
use super::snooze::{snooze_messages, snoozed_list, unsnooze_message, MailSnoozeItemV1};
use super::*;

/// Headers of the waiting folder read to name its snoozed messages.
const WAITING_SCAN: u32 = 500;

/// The admission of an AI call and the short, non-waiting permit.
fn ask_permit() -> Result<tokio::sync::SemaphorePermit<'static>, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)
}

/// A snoozed message as an AI tool lists it. `from` and `subject` are empty
/// when the waiting folder is not saved on this computer.
#[derive(Clone, Debug, Default)]
pub(crate) struct AskSnoozed {
    pub(crate) account: String,
    pub(crate) message_id: String,
    pub(crate) until: u32,
    pub(crate) from: String,
    pub(crate) subject: String,
}

/// Snoozes messages of one folder until `until`. The Message-ID of each comes
/// from the stored headers; returns the uids that have none, which stay.
pub(crate) async fn ask_snooze(
    app: &tauri::AppHandle,
    account: &str,
    folder: &str,
    uids: &[u32],
    until: u32,
) -> Result<Vec<u32>, MailErrorV1> {
    let _permit = ask_permit()?;
    folder_path_input(folder)?;
    let (id, path, list) = (account.to_owned(), folder.to_owned(), uids.to_vec());
    let found = db(move |cache| {
        let mut found = Vec::with_capacity(list.len());
        for uid in list {
            let message_id = cache
                .cached_headers(&id, &path, uid.checked_add(1), 1)?
                .into_iter()
                .find(|row| row.uid == uid)
                .and_then(|row| row.message_id)
                .and_then(|id| zephium_mail::snooze::clean_message_id(&id));
            found.push((uid, message_id));
        }
        Ok(found)
    })
    .await?;
    let mut items = Vec::new();
    let mut without = Vec::new();
    for (uid, message_id) in found {
        match message_id {
            Some(message_id) => items.push(MailSnoozeItemV1 { uid, message_id }),
            None => without.push(uid),
        }
    }
    if !items.is_empty() {
        snooze_messages(app, account, folder, &items, until).await?;
    }
    Ok(without)
}

/// The first `limit` snoozed messages, soonest first.
pub(crate) async fn ask_snoozed(limit: usize) -> Result<Vec<AskSnoozed>, MailErrorV1> {
    let _permit = ask_permit()?;
    let mut waiting: HashMap<(String, String), Vec<MailMessageRecord>> = HashMap::new();
    let mut out = Vec::new();
    for entry in snoozed_list().into_iter().take(limit) {
        let key = (entry.account.clone(), entry.folder.clone());
        if !waiting.contains_key(&key) {
            let (id, path) = key.clone();
            let rows = db(move |cache| cache.cached_headers(&id, &path, None, WAITING_SCAN))
                .await
                .unwrap_or_default();
            waiting.insert(key.clone(), rows);
        }
        let header = waiting
            .get(&key)
            .and_then(|rows| {
                rows.iter().find(|row| {
                    row.message_id
                        .as_deref()
                        .and_then(zephium_mail::snooze::clean_message_id)
                        .as_deref()
                        == Some(entry.message_id.as_str())
                })
            })
            .map(header_from_record);
        out.push(AskSnoozed {
            from: header
                .as_ref()
                .map(|header| super::ask::ask_header(header).from)
                .unwrap_or_default(),
            subject: header.map(|header| header.subject).unwrap_or_default(),
            account: entry.account,
            message_id: entry.message_id,
            until: entry.until,
        });
    }
    Ok(out)
}

/// Brings one snoozed message back to the Inbox now.
pub(crate) async fn ask_unsnooze(
    app: &tauri::AppHandle,
    account: &str,
    message_id: &str,
) -> Result<(), MailErrorV1> {
    let _permit = ask_permit()?;
    unsnooze_message(app, account, message_id)
        .await
        .map_err(Into::into)
}

/// The first `limit` scheduled messages, soonest first (`mail_scheduled`).
pub(crate) async fn ask_scheduled(limit: usize) -> Result<Vec<MailScheduledV1>, MailErrorV1> {
    let _permit = ask_permit()?;
    scheduled_list(limit).await.map_err(Into::into)
}

/// One scheduled message by id, for the card of a change to it (its recipients
/// and subject are read from the sealed draft).
pub(crate) async fn ask_scheduled_one(id: &str) -> Result<MailScheduledV1, MailErrorV1> {
    let _permit = ask_permit()?;
    let wanted = id.to_owned();
    let record = db(move |cache| cache.scheduled_one(&wanted))
        .await?
        .ok_or(MailError::NotFound)?;
    Ok(listed(record).await)
}

/// Moves one scheduled message to `send_at` (Unix seconds) (`mail_reschedule`).
pub(crate) async fn ask_reschedule(
    app: &tauri::AppHandle,
    id: String,
    send_at: u32,
) -> Result<(), MailErrorV1> {
    let _permit = ask_permit()?;
    reschedule_message(app, id, send_at)
        .await
        .map_err(Into::into)
}

/// Cancels one scheduled message: it is removed and never sent (`mail_cancel_scheduled`).
pub(crate) async fn ask_cancel_scheduled(
    app: &tauri::AppHandle,
    id: String,
) -> Result<(), MailErrorV1> {
    let _permit = ask_permit()?;
    cancel_scheduled_message(app, id).await.map_err(Into::into)
}
