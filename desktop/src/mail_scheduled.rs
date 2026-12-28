//! Fork-owned (T-706): Send later. A scheduled message is the same draft
//! `mail_send` takes, sealed with its own key from the OS vault
//! ([`cache_seal::SCHEDULED_KEY_TARGET`]) and kept in `fork.sqlite`
//! (`mail_scheduled`, `FORK_META` v10). While Mail is on, one task sends what
//! is due, one message at a time; a failed try waits longer each time and
//! gives up after [`MAX_ATTEMPTS`], leaving the message listed with the reason
//! until the person sends it again, edits it or cancels it. The app has to be
//! running for a message to go out.

use super::*;
use zephium_mail::cache_seal::ScheduledKeyVault;
use zephium_store::mail_cache::ScheduledRecord;

/// Tries before a message is left for the person to look at.
pub(super) const MAX_ATTEMPTS: u32 = 5;
/// How often the queue is looked at when nothing wakes it sooner.
const SCHEDULE_CHECK: Duration = Duration::from_secs(15);
/// The furthest ahead a message can be scheduled.
const MAX_AHEAD_SECS: i64 = 366 * 24 * 60 * 60;
/// Messages sent per pass; the rest wait for the next pass.
const PER_PASS: usize = 5;

/// A scheduled message as the frame lists it: enough to recognise it.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq)]
pub(crate) struct MailScheduledV1 {
    pub(crate) id: String,
    pub(crate) account: String,
    /// When it goes out, Unix seconds.
    pub(crate) send_at: u32,
    pub(crate) subject: String,
    pub(crate) to: Vec<MailAddressV1>,
    /// Failed tries so far.
    pub(crate) attempts: u32,
    /// Why the last try failed.
    pub(crate) failure: Option<MailErrorV1>,
    /// No more tries: it waits for the person.
    pub(crate) stopped: bool,
}

static SCHEDULED_KEY: Mutex<Option<CacheKey>> = Mutex::new(None);
/// Wakes the sending task when a message was scheduled or moved.
static WAKE: OnceLock<Notify> = OnceLock::new();
/// The message being sent now; it cannot be edited or cancelled meanwhile.
static SENDING: Mutex<Option<String>> = Mutex::new(None);

fn wake() -> &'static Notify {
    WAKE.get_or_init(Notify::new)
}

async fn scheduled_key() -> Result<CacheKey, MailError> {
    if let Some(key) = SCHEDULED_KEY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        return Ok(key);
    }
    let loaded = tokio::task::spawn_blocking(|| cache_seal::load_or_create(&ScheduledKeyVault))
        .await
        .map_err(|_| MailError::Internal)??;
    let mut guard = SCHEDULED_KEY.lock().unwrap_or_else(|e| e.into_inner());
    Ok(guard.get_or_insert(loaded).clone())
}

/// Binds a sealed message to its row: it opens only as that account's message.
fn context(account: &str, id: &str) -> Vec<u8> {
    let mut out = b"scheduled\0".to_vec();
    out.extend_from_slice(account.as_bytes());
    out.push(0);
    out.extend_from_slice(id.as_bytes());
    out
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

fn new_id() -> Result<String, MailError> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|_| MailError::Internal)?;
    let mut id = String::from("s");
    for byte in bytes {
        id.push_str(&format!("{byte:02x}"));
    }
    Ok(id)
}

/// A time the person may choose: not in the past (a minute's slack for a
/// slow click) and at most a year ahead.
pub(crate) fn time_ok(send_at: u32, now: i64) -> Option<i64> {
    let at = i64::from(send_at);
    (at >= now - 60 && at <= now + MAX_AHEAD_SECS).then_some(at.max(now))
}

/// How long a failed try waits: 1, 2, 4, 8, then 16 minutes.
pub(super) fn retry_after(attempts: u32) -> i64 {
    60 * (1_i64 << attempts.min(4))
}

fn error_code(error: MailError) -> String {
    serde_json::to_value(MailErrorV1::from(error))
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "internal".to_owned())
}

fn error_from_code(code: &str) -> Option<MailErrorV1> {
    serde_json::from_value(serde_json::Value::String(code.to_owned())).ok()
}

async fn open_draft(record: &ScheduledRecord) -> Result<MailDraftV1, MailError> {
    let key = scheduled_key().await?;
    let plain = cache_seal::open(
        &key,
        &context(&record.account_id, &record.id),
        &record.sealed,
    )?;
    serde_json::from_slice(&plain).map_err(|_| MailError::Internal)
}

fn changed(app: &tauri::AppHandle, account: &str) {
    emit(
        app,
        &MailChanged {
            account: account.to_owned(),
            kind: MailChangeKindV1::Scheduled,
            folder: None,
            unread: 0,
            new_messages: 0,
        },
    );
}

fn busy_sending(id: &str) -> bool {
    SENDING.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(id)
}

/// Schedules a message to be sent at `send_at` (Unix seconds) and returns its
/// id. The message is checked as `mail_send` checks it; an invitation answer
/// cannot wait.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_schedule_send(
    caller: WebviewWindow,
    account: String,
    draft: MailDraftV1,
    send_at: u32,
) -> Reply<String> {
    let _permit = gate(&caller, "mail_schedule_send")?;
    schedule_message(caller.app_handle(), account, draft, send_at)
        .await
        .map_err(Into::into)
}

/// The body of `mail_schedule_send`, shared with the AI tool, which has passed
/// its own admission.
async fn schedule_message(
    app: &tauri::AppHandle,
    account: String,
    draft: MailDraftV1,
    send_at: u32,
) -> Result<String, MailError> {
    let outcome = async {
        let at = time_ok(send_at, now_secs()).ok_or(MailError::InvalidInput)?;
        if draft.calendar.is_some() || draft.to.len() + draft.cc.len() + draft.bcc.len() == 0 {
            return Err(MailError::InvalidInput);
        }
        // Checked now, so a message that could never go out is refused at once.
        draft_in(&draft).map_err(|_| MailError::InvalidInput)?;
        let loaded = load_account(&account).await?;
        let id = new_id()?;
        let key = scheduled_key().await?;
        let plain = Zeroizing::new(serde_json::to_vec(&draft).map_err(|_| MailError::Internal)?);
        let sealed = cache_seal::seal(&key, &context(&loaded.id, &id), &plain)?;
        let record = ScheduledRecord {
            id: id.clone(),
            account_id: loaded.id.clone(),
            send_at: at,
            created_at: now_secs(),
            attempts: 0,
            failure: None,
            sealed,
        };
        if !db(move |cache| cache.schedule(&record)).await? {
            return Err(MailError::TooLarge);
        }
        changed(app, &loaded.id);
        wake().notify_one();
        Ok(id)
    }
    .await;
    log("schedule_send", outcome.is_ok());
    outcome
}

/// Schedules a message the AI tools built (`mail_send_later`), the same way as
/// `mail_schedule_send`.
#[cfg(feature = "work-product")]
pub(crate) async fn schedule_draft(
    app: &tauri::AppHandle,
    account: String,
    draft: &Draft,
    send_at: u32,
) -> Result<(), MailErrorV1> {
    let _permit = ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)?;
    schedule_message(app, account, stored_form(draft), send_at)
        .await
        .map(drop)
        .map_err(Into::into)
}

/// A built message in the form that is stored. The AI tools make neither an
/// invitation answer nor a signed or encrypted message.
#[cfg(feature = "work-product")]
fn stored_form(draft: &Draft) -> MailDraftV1 {
    use base64::Engine as _;
    let addresses = |list: &[zephium_mail::model::Address]| {
        list.iter()
            .map(|address| MailAddressV1 {
                name: address.name.clone(),
                email: address.email.clone(),
            })
            .collect()
    };
    MailDraftV1 {
        to: addresses(&draft.to),
        cc: addresses(&draft.cc),
        bcc: addresses(&draft.bcc),
        subject: draft.subject.clone(),
        text: draft.text.clone(),
        html: draft.html.clone(),
        attachments: draft
            .attachments
            .iter()
            .map(|attachment| MailOutgoingAttachmentV1 {
                filename: attachment.filename.clone(),
                content_type: attachment.content_type.clone(),
                data_base64: base64::engine::general_purpose::STANDARD.encode(&attachment.data),
            })
            .collect(),
        in_reply_to: draft.in_reply_to.clone(),
        references: draft.references.clone(),
        calendar: None,
        protection: None,
    }
}

/// Every scheduled message, soonest first.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_scheduled(caller: WebviewWindow) -> Reply<Vec<MailScheduledV1>> {
    let _permit = gate(&caller, "mail_scheduled")?;
    scheduled_list(usize::MAX).await.map_err(Into::into)
}

/// The first `limit` scheduled messages, soonest first: the body of
/// `mail_scheduled`, shared with the AI tool, which has passed its own admission.
pub(super) async fn scheduled_list(limit: usize) -> Result<Vec<MailScheduledV1>, MailError> {
    let outcome = async {
        let records = db(|cache| cache.scheduled()).await?;
        let mut out = Vec::with_capacity(records.len().min(limit));
        for record in records.into_iter().take(limit) {
            out.push(listed(record).await);
        }
        Ok::<_, MailError>(out)
    }
    .await;
    log("scheduled", outcome.is_ok());
    outcome
}

/// A scheduled message as the frame lists it. One that no longer opens (its
/// key is gone) is still listed, so it can be cancelled.
pub(super) async fn listed(record: ScheduledRecord) -> MailScheduledV1 {
    let (subject, to) = match open_draft(&record).await {
        Ok(draft) => (draft.subject, draft.to),
        Err(_) => (String::new(), Vec::new()),
    };
    MailScheduledV1 {
        id: record.id,
        account: record.account_id,
        send_at: u32::try_from(record.send_at).unwrap_or(u32::MAX),
        subject,
        to,
        attempts: record.attempts,
        failure: record.failure.as_deref().and_then(error_from_code),
        stopped: record.attempts >= MAX_ATTEMPTS,
    }
}

/// The whole scheduled message, to open it in the composer. It stays
/// scheduled until it is cancelled.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_scheduled_draft(caller: WebviewWindow, id: String) -> Reply<MailDraftV1> {
    let _permit = gate(&caller, "mail_scheduled_draft")?;
    let outcome = async {
        let wanted = id.clone();
        let record = db(move |cache| cache.scheduled_one(&wanted))
            .await?
            .ok_or(MailError::NotFound)?;
        open_draft(&record).await
    }
    .await;
    log("scheduled_draft", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Moves a scheduled message to another time; one that stopped trying starts again.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_reschedule(caller: WebviewWindow, id: String, send_at: u32) -> Reply<()> {
    let _permit = gate(&caller, "mail_reschedule")?;
    let app = caller.app_handle().clone();
    reschedule_message(&app, id, send_at)
        .await
        .map_err(Into::into)
}

/// The body of `mail_reschedule`, shared with the AI tool, which has passed its
/// own admission.
pub(super) async fn reschedule_message(
    app: &tauri::AppHandle,
    id: String,
    send_at: u32,
) -> Result<(), MailError> {
    let outcome = async {
        let at = time_ok(send_at, now_secs()).ok_or(MailError::InvalidInput)?;
        if busy_sending(&id) {
            return Err(MailError::Busy);
        }
        let wanted = id.clone();
        let record = db(move |cache| cache.scheduled_one(&wanted))
            .await?
            .ok_or(MailError::NotFound)?;
        if !db(move |cache| cache.reschedule(&id, at)).await? {
            return Err(MailError::NotFound);
        }
        changed(app, &record.account_id);
        wake().notify_one();
        Ok(())
    }
    .await;
    log("reschedule", outcome.is_ok());
    outcome
}

/// Cancels a scheduled message: it is removed and never sent. One being sent
/// at this moment cannot be stopped and answers `busy`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_cancel_scheduled(caller: WebviewWindow, id: String) -> Reply<()> {
    let _permit = gate(&caller, "mail_cancel_scheduled")?;
    let app = caller.app_handle().clone();
    cancel_scheduled_message(&app, id).await.map_err(Into::into)
}

/// The body of `mail_cancel_scheduled`, shared with the AI tool, which has
/// passed its own admission.
pub(super) async fn cancel_scheduled_message(
    app: &tauri::AppHandle,
    id: String,
) -> Result<(), MailError> {
    let outcome = async {
        if busy_sending(&id) {
            return Err(MailError::Busy);
        }
        let wanted = id.clone();
        let record = db(move |cache| cache.scheduled_one(&wanted))
            .await?
            .ok_or(MailError::NotFound)?;
        if !db(move |cache| cache.unschedule(&id)).await? {
            return Err(MailError::NotFound);
        }
        changed(app, &record.account_id);
        Ok(())
    }
    .await;
    log("cancel_scheduled", outcome.is_ok());
    outcome
}

/// Sends one due message. Its row is removed only after the server took it.
async fn send_one(app: &tauri::AppHandle, id: String) {
    let wanted = id.clone();
    let Ok(Some(record)) = db(move |cache| cache.scheduled_one(&wanted)).await else {
        return;
    };
    *SENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.clone());
    let outcome = async {
        let draft = open_draft(&record).await?;
        let draft = draft_in(&draft).map_err(|_| MailError::InvalidInput)?;
        let account = load_account(&record.account_id).await?;
        runtime().engine.send(&account, &draft).await
    }
    .await;
    let sent = outcome.is_ok();
    let done = id.clone();
    let stored = match outcome {
        Ok(_) => db(move |cache| cache.unschedule(&done)).await,
        Err(error) => {
            let code = error_code(error);
            let retry = now_secs() + retry_after(record.attempts);
            db(move |cache| cache.scheduled_failed(&done, &code, retry)).await
        }
    };
    *SENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    log("scheduled_send", sent && stored.is_ok());
    changed(app, &record.account_id);
}

/// Sends what is due while Mail is on, until shutdown.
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
                let now = now_secs();
                if let Ok(due) =
                    db(move |cache| cache.scheduled_due(now, MAX_ATTEMPTS, PER_PASS)).await
                {
                    for id in due {
                        if shutdown_started(&app) || !enabled() {
                            break;
                        }
                        send_one(&app, id).await;
                    }
                }
            }
            let _ = tokio::time::timeout(SCHEDULE_CHECK, wake().notified()).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_bounded_to_now_and_a_year_ahead() {
        let now: i64 = 1_000_000;
        assert_eq!(time_ok(1_000_030, now), Some(now + 30));
        // A slow click a few seconds late still sends at once.
        assert_eq!(time_ok(999_990, now), Some(now));
        assert_eq!(time_ok(999_880, now), None);
        assert_eq!(
            time_ok(u32::try_from(now + MAX_AHEAD_SECS + 1).unwrap(), now),
            None
        );
        assert_eq!(time_ok(0, now), None);
    }

    #[test]
    fn failed_tries_wait_longer_each_time() {
        assert_eq!(
            (0..6).map(retry_after).collect::<Vec<_>>(),
            vec![60, 120, 240, 480, 960, 960]
        );
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn a_built_message_is_stored_as_it_would_be_sent() {
        let built = Draft {
            to: vec![zephium_mail::model::Address {
                name: None,
                email: "a@example.test".to_owned(),
            }],
            subject: "Hi".to_owned(),
            text: "line\n".to_owned(),
            attachments: vec![zephium_mail::model::OutgoingAttachment {
                filename: "a.txt".to_owned(),
                content_type: "text/plain".to_owned(),
                data: vec![0, 1, 255],
            }],
            in_reply_to: Some("x@y".to_owned()),
            references: vec!["x@y".to_owned()],
            ..Draft::default()
        };
        assert_eq!(draft_in(&stored_form(&built)).ok(), Some(built));
    }

    #[test]
    fn failure_codes_round_trip() {
        let code = error_code(MailError::AuthFailed);
        assert_eq!(code, "auth_failed");
        assert_eq!(error_from_code(&code), Some(MailErrorV1::AuthFailed));
        assert_eq!(error_from_code("nonsense"), None);
    }

    #[test]
    fn a_sealed_message_opens_only_for_its_own_row() {
        let key = CacheKey::generate().unwrap();
        let sealed = cache_seal::seal(&key, &context("a1", "s1"), b"{}").unwrap();
        assert!(cache_seal::open(&key, &context("a1", "s1"), &sealed).is_ok());
        assert!(cache_seal::open(&key, &context("a1", "s2"), &sealed).is_err());
        assert!(cache_seal::open(&key, &context("a2", "s1"), &sealed).is_err());
    }
}
