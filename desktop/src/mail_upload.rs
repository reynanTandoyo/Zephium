//! Fork-owned (T-1154): a message over 64 KiB reaches Mail in pieces.
//!
//! The webview host drops any command body over 64 KiB and the call never
//! settles, so `mail_send`, `mail_save_draft` and `mail_schedule_send` cannot
//! carry a long HTML body or an attachment of about 45 KB or more. The frame
//! opens a staging area (`mail_upload_begin`), sends the large strings in
//! order, each in a piece that fits one command (`mail_upload_piece`), then
//! calls the `_staged` twin of the command it wants with the rest of the
//! draft: recipients, subject and so on, and empty strings where the large
//! ones belong. The pieces are joined to the draft here and the draft goes the
//! same way a whole one does, so every check of the whole path still applies.
//!
//! Staging is bounded in count, size and age, takes each piece only in order,
//! and is consumed by the command that uses it. Nothing here logs an address,
//! a subject or content.

use super::*;
use std::time::Instant;

/// Refuses more files, a larger file or more bytes in all than one message may
/// carry (T-1355), counted as the base64 text the frame would stage.
#[cfg(feature = "work-product")]
pub(super) fn files_fit(sizes: impl Iterator<Item = usize>) -> Result<(), MailError> {
    let (mut count, mut total) = (0_u32, 0_usize);
    for size in sizes {
        count = count.saturating_add(1);
        total = total.saturating_add(size.div_ceil(3).saturating_mul(4));
        if size > MAX_DRAFT_ATTACHMENT_BYTES
            || count > MAX_STAGED_ATTACHMENTS
            || total > MAX_DRAFT_BYTES
        {
            return Err(MailError::TooLarge);
        }
    }
    Ok(())
}

/// Staged messages at once; one more is refused with `busy`.
const MAX_UPLOADS: usize = 4;
/// How long a staged message waits for its command before it is dropped.
const UPLOAD_LIFETIME: Duration = Duration::from_secs(15 * 60);
/// The largest piece one command may carry, a little under the host's limit.
const MAX_PIECE_BYTES: usize = 60 * 1024;
/// Slot of the plain-text body.
const SLOT_TEXT: u32 = 0;
/// Slot of the HTML body.
const SLOT_HTML: u32 = 1;
/// Slot of the first attachment's base64 text; attachment `n` is `2 + n`.
const SLOT_FIRST_ATTACHMENT: u32 = 2;
/// Attachments one staged message may carry.
const MAX_STAGED_ATTACHMENTS: u32 = 64;

/// What the frame delivered so far for one message.
#[derive(Default)]
struct Staged {
    text: String,
    html: String,
    attachments: Vec<String>,
    /// The sequence number the next piece must carry.
    next: u32,
    /// Bytes held, over all slots.
    total: usize,
}

impl Staged {
    fn add(&mut self, slot: u32, seq: u32, piece: &str) -> Result<(), MailError> {
        if seq != self.next || piece.len() > MAX_PIECE_BYTES {
            return Err(MailError::InvalidInput);
        }
        let total = self.total.saturating_add(piece.len());
        if total > MAX_DRAFT_BYTES {
            return Err(MailError::TooLarge);
        }
        let target = match slot {
            SLOT_TEXT => &mut self.text,
            SLOT_HTML => &mut self.html,
            slot if (SLOT_FIRST_ATTACHMENT
                ..SLOT_FIRST_ATTACHMENT.saturating_add(MAX_STAGED_ATTACHMENTS))
                .contains(&slot) =>
            {
                let index = (slot - SLOT_FIRST_ATTACHMENT) as usize;
                if self.attachments.len() <= index {
                    self.attachments.resize(index + 1, String::new());
                }
                &mut self.attachments[index]
            }
            _ => return Err(MailError::InvalidInput),
        };
        target.push_str(piece);
        self.total = total;
        self.next = self.next.checked_add(1).ok_or(MailError::InvalidInput)?;
        Ok(())
    }

    /// Joins the pieces to `draft`, whose staged fields the frame left empty.
    fn assemble(self, mut draft: MailDraftV1) -> Result<MailDraftV1, MailError> {
        if self.attachments.len() > draft.attachments.len() {
            return Err(MailError::InvalidInput);
        }
        draft.text.push_str(&self.text);
        if !self.html.is_empty() {
            let mut html = draft.html.take().unwrap_or_default();
            html.push_str(&self.html);
            draft.html = Some(html);
        }
        for (attachment, data) in draft.attachments.iter_mut().zip(self.attachments) {
            attachment.data_base64.push_str(&data);
        }
        Ok(draft)
    }
}

/// The staging areas, newest last.
struct Uploads {
    items: Vec<(String, Instant, Staged)>,
}

impl Uploads {
    const fn new() -> Self {
        Self { items: Vec::new() }
    }

    fn expire(&mut self, now: Instant) {
        self.items
            .retain(|(_, started, _)| now.saturating_duration_since(*started) < UPLOAD_LIFETIME);
    }

    fn begin(&mut self, id: String, now: Instant) -> Result<(), MailError> {
        self.expire(now);
        if self.items.len() >= MAX_UPLOADS {
            return Err(MailError::Busy);
        }
        self.items.push((id, now, Staged::default()));
        Ok(())
    }

    /// Adds one piece. A refused piece drops the whole staged message: it can
    /// no longer be complete, and nothing should linger.
    fn piece(
        &mut self,
        id: &str,
        slot: u32,
        seq: u32,
        piece: &str,
        now: Instant,
    ) -> Result<(), MailError> {
        self.expire(now);
        let at = self
            .items
            .iter()
            .position(|(held, _, _)| held == id)
            .ok_or(MailError::NotFound)?;
        let added = self.items[at].2.add(slot, seq, piece);
        if added.is_err() {
            self.items.remove(at);
        }
        added
    }

    /// Hands the staged message to its command; it cannot be used twice.
    fn take(&mut self, id: &str, now: Instant) -> Result<Staged, MailError> {
        self.expire(now);
        let at = self
            .items
            .iter()
            .position(|(held, _, _)| held == id)
            .ok_or(MailError::NotFound)?;
        Ok(self.items.remove(at).2)
    }

    fn cancel(&mut self, id: &str) {
        self.items.retain(|(held, _, _)| held != id);
    }
}

static UPLOADS: Mutex<Uploads> = Mutex::new(Uploads::new());

fn uploads() -> std::sync::MutexGuard<'static, Uploads> {
    UPLOADS.lock().unwrap_or_else(|e| e.into_inner())
}

fn new_upload_id() -> Result<String, MailError> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|_| MailError::Internal)?;
    let mut id = String::from("u");
    for byte in bytes {
        id.push_str(&format!("{byte:02x}"));
    }
    Ok(id)
}

/// The staged message as a whole draft, `upload` consumed.
fn staged_draft(upload: &str, draft: MailDraftV1) -> Result<MailDraftV1, MailError> {
    let staged = uploads().take(upload, Instant::now())?;
    staged.assemble(draft)
}

/// Opens a staging area and returns its id. At most four are open at once.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_upload_begin(caller: WebviewWindow) -> Reply<String> {
    let _permit = gate(&caller, "mail_upload_begin")?;
    let outcome = new_upload_id().and_then(|id| {
        uploads().begin(id.clone(), Instant::now())?;
        Ok(id)
    });
    log("upload_begin", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Adds the next piece of one large string to a staging area. `slot` is 0 for
/// the text body, 1 for the HTML body and 2 plus the attachment's position for
/// an attachment's base64 text. `seq` counts the pieces of the whole upload
/// from 0, so a lost or repeated piece is refused instead of corrupting the
/// message. A refused piece drops the staging area.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_upload_piece(
    caller: WebviewWindow,
    upload: String,
    slot: u32,
    seq: u32,
    piece: String,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_upload_piece")?;
    let outcome = uploads().piece(&upload, slot, seq, &piece, Instant::now());
    // One line per refusal; the hundreds of good pieces stay silent.
    if outcome.is_err() {
        log("upload_piece", false);
    }
    outcome.map_err(Into::into)
}

/// Drops a staging area the frame no longer needs. An unknown id is fine.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_upload_cancel(caller: WebviewWindow, upload: String) -> Reply<()> {
    let _permit = gate(&caller, "mail_upload_cancel")?;
    uploads().cancel(&upload);
    Ok(())
}

/// `mail_send` for a draft whose large strings were staged under `upload`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_send_staged(
    caller: WebviewWindow,
    account: String,
    upload: String,
    draft: MailDraftV1,
) -> Reply<MailSendOutcomeV1> {
    let _permit = gate(&caller, "mail_send_staged")?;
    let outcome = async {
        let draft = staged_draft(&upload, draft)?;
        send_draft(&account, &draft).await
    }
    .await;
    log("send_staged", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// `mail_save_draft` for a draft whose large strings were staged under `upload`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_save_draft_staged(
    caller: WebviewWindow,
    account: String,
    upload: String,
    draft: MailDraftV1,
    replaces: Option<String>,
) -> Reply<String> {
    let _permit = gate(&caller, "mail_save_draft_staged")?;
    let outcome = async {
        let draft = staged_draft(&upload, draft)?;
        save_draft_as(&account, &draft, replaces.as_deref()).await
    }
    .await;
    log("save_draft_staged", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// `mail_schedule_send` for a draft whose large strings were staged under `upload`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_schedule_send_staged(
    caller: WebviewWindow,
    account: String,
    upload: String,
    draft: MailDraftV1,
    send_at: u32,
) -> Reply<String> {
    let _permit = gate(&caller, "mail_schedule_send_staged")?;
    let outcome = match staged_draft(&upload, draft) {
        // The joined draft goes through the whole-draft command, so it is
        // checked and sealed exactly as a draft that came in one piece.
        Ok(draft) => scheduled::mail_schedule_send(caller, account, draft, send_at).await,
        Err(error) => Err(error.into()),
    };
    log("schedule_send_staged", outcome.is_ok());
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skeleton(attachments: usize) -> MailDraftV1 {
        MailDraftV1 {
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            subject: "s".to_owned(),
            text: String::new(),
            html: None,
            attachments: (0..attachments)
                .map(|n| MailOutgoingAttachmentV1 {
                    filename: format!("f{n}"),
                    content_type: "application/octet-stream".to_owned(),
                    data_base64: String::new(),
                })
                .collect(),
            in_reply_to: None,
            references: Vec::new(),
            calendar: None,
            protection: None,
        }
    }

    fn started() -> (Uploads, Instant) {
        let now = Instant::now();
        let mut held = Uploads::new();
        held.begin("u1".to_owned(), now).unwrap();
        (held, now)
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn the_limits_of_files_hold() {
        assert!(files_fit([MAX_DRAFT_ATTACHMENT_BYTES].into_iter()).is_ok());
        for sizes in [
            vec![MAX_DRAFT_ATTACHMENT_BYTES + 1],
            vec![MAX_DRAFT_ATTACHMENT_BYTES; 3],
            vec![1; MAX_STAGED_ATTACHMENTS as usize + 1],
        ] {
            assert_eq!(files_fit(sizes.into_iter()), Err(MailError::TooLarge));
        }
    }

    #[test]
    fn pieces_join_in_order_into_their_fields() {
        let (mut held, now) = started();
        held.piece("u1", SLOT_TEXT, 0, "Hel", now).unwrap();
        held.piece("u1", SLOT_TEXT, 1, "lo", now).unwrap();
        held.piece("u1", SLOT_HTML, 2, "<p>", now).unwrap();
        held.piece("u1", SLOT_HTML, 3, "x</p>", now).unwrap();
        held.piece("u1", SLOT_FIRST_ATTACHMENT + 1, 4, "QUJD", now)
            .unwrap();
        held.piece("u1", SLOT_FIRST_ATTACHMENT + 1, 5, "REVG", now)
            .unwrap();
        let draft = held.take("u1", now).unwrap().assemble(skeleton(2)).unwrap();
        assert_eq!(draft.text, "Hello");
        assert_eq!(draft.html.as_deref(), Some("<p>x</p>"));
        assert_eq!(draft.attachments[0].data_base64, "");
        assert_eq!(draft.attachments[1].data_base64, "QUJDREVG");
        // Consumed: the same staging area cannot be used twice.
        assert_eq!(held.take("u1", now).err(), Some(MailError::NotFound));
    }

    #[test]
    fn a_draft_without_staged_html_keeps_its_own() {
        let (mut held, now) = started();
        held.piece("u1", SLOT_TEXT, 0, "body", now).unwrap();
        let mut base = skeleton(0);
        base.html = Some("<b>own</b>".to_owned());
        let draft = held.take("u1", now).unwrap().assemble(base).unwrap();
        assert_eq!(draft.html.as_deref(), Some("<b>own</b>"));
        assert_eq!(draft.text, "body");
    }

    #[test]
    fn a_piece_out_of_order_or_repeated_is_refused_and_drops_the_upload() {
        for seq in [2, 0] {
            let (mut held, now) = started();
            held.piece("u1", SLOT_TEXT, 0, "a", now).unwrap();
            assert_eq!(
                held.piece("u1", SLOT_TEXT, seq, "b", now).err(),
                Some(MailError::InvalidInput)
            );
            assert_eq!(held.take("u1", now).err(), Some(MailError::NotFound));
        }
        let (mut held, now) = started();
        assert_eq!(
            held.piece("u1", SLOT_TEXT, 3, "a", now).err(),
            Some(MailError::InvalidInput)
        );
    }

    #[test]
    fn unknown_slots_and_unknown_ids_are_refused() {
        let (mut held, now) = started();
        assert_eq!(
            held.piece("nope", SLOT_TEXT, 0, "a", now).err(),
            Some(MailError::NotFound)
        );
        let past = SLOT_FIRST_ATTACHMENT + MAX_STAGED_ATTACHMENTS;
        assert_eq!(
            held.piece("u1", past, 0, "a", now).err(),
            Some(MailError::InvalidInput)
        );
    }

    #[test]
    fn more_attachments_than_the_draft_names_is_refused() {
        let (mut held, now) = started();
        held.piece("u1", SLOT_FIRST_ATTACHMENT + 2, 0, "QQ==", now)
            .unwrap();
        let staged = held.take("u1", now).unwrap();
        assert_eq!(
            staged.assemble(skeleton(2)).err(),
            Some(MailError::InvalidInput)
        );
    }

    #[test]
    fn size_piece_and_count_bounds_hold() {
        let (mut held, now) = started();
        let big = "a".repeat(MAX_PIECE_BYTES + 1);
        assert_eq!(
            held.piece("u1", SLOT_TEXT, 0, &big, now).err(),
            Some(MailError::InvalidInput)
        );

        let mut staged = Staged {
            total: MAX_DRAFT_BYTES,
            ..Staged::default()
        };
        assert_eq!(
            staged.add(SLOT_TEXT, 0, "a").err(),
            Some(MailError::TooLarge)
        );

        let mut held = Uploads::new();
        for n in 0..MAX_UPLOADS {
            held.begin(format!("u{n}"), now).unwrap();
        }
        assert_eq!(
            held.begin("extra".to_owned(), now).err(),
            Some(MailError::Busy)
        );
        held.cancel("u0");
        held.begin("extra".to_owned(), now).unwrap();
    }

    #[test]
    fn a_staged_message_expires() {
        let (mut held, now) = started();
        let later = now + UPLOAD_LIFETIME;
        assert_eq!(
            held.piece("u1", SLOT_TEXT, 0, "a", later).err(),
            Some(MailError::NotFound)
        );
        // The expired one no longer counts against the limit.
        for n in 0..MAX_UPLOADS {
            held.begin(format!("v{n}"), later).unwrap();
        }
    }

    #[test]
    fn upload_ids_are_distinct_and_plain() {
        let a = new_upload_id().unwrap();
        let b = new_upload_id().unwrap();
        assert_ne!(a, b);
        assert!(a.len() == 25 && a.bytes().all(|c| c.is_ascii_alphanumeric()));
    }
}
