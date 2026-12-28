//! Fork-owned: the Mail work behind the AI tools for drafts
//! (`docs/fork-ai-tools.md`). A child module of `mail.rs`. A draft is always
//! read from the server, never from the body cache: a draft that was saved
//! again has a new number, so a change of the old one is refused as gone.

use super::*;

/// One stored draft as the server holds it now.
pub(crate) struct AskDraft {
    /// The account's address.
    pub(crate) from: String,
    pub(crate) body: MessageBody,
    /// The `Bcc` header, which the parsed message does not carry.
    pub(crate) bcc: Option<String>,
}

/// What a change gives; `None` keeps what the draft has.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct AskDraftChange {
    pub(crate) to: Option<Vec<String>>,
    pub(crate) cc: Option<Vec<String>>,
    pub(crate) subject: Option<String>,
    pub(crate) body: Option<String>,
}

fn ask_permit() -> Result<tokio::sync::SemaphorePermit<'static>, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)
}

/// The value of the `Bcc` header of a raw message, unfolded.
fn bcc_header(raw: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(raw);
    let mut found: Option<String> = None;
    for line in text.lines().take_while(|line| !line.is_empty()) {
        let folded = line.starts_with([' ', '\t']);
        match &mut found {
            Some(value) if folded => {
                value.push(' ');
                value.push_str(line.trim());
            }
            Some(_) => break,
            None => {
                if let Some((name, value)) = line.split_once(':') {
                    if !folded && name.eq_ignore_ascii_case("bcc") {
                        found = Some(value.trim().to_owned());
                    }
                }
            }
        }
    }
    found.filter(|value| !value.is_empty())
}

pub(super) async fn load(account: &Account, folder: &str, uid: u32) -> Result<AskDraft, MailError> {
    folder_path_input(folder)?;
    let body = runtime().engine.message(account, folder, uid).await?;
    let raw = runtime().engine.raw_message(account, folder, uid).await?;
    Ok(AskDraft {
        from: account.email.clone(),
        body,
        bcc: bcc_header(&raw),
    })
}

/// The draft `uid` of `folder`. The caller checks that the folder is Drafts.
pub(crate) async fn ask_load_draft(
    account: &str,
    folder: &str,
    uid: u32,
) -> Result<AskDraft, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        let account = load_account(account).await?;
        load(&account, folder, uid).await
    }
    .await;
    log("ask_load_draft", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The message a change stores. A new text drops the formatted version, which
/// would still say the old one. Attachments and the reply reference stay.
pub(super) fn changed(
    body: &MessageBody,
    change: AskDraftChange,
    attachments: Vec<OutgoingAttachment>,
) -> Draft {
    let plain = |list: Vec<String>| -> Vec<Address> {
        list.into_iter()
            .map(|email| Address { name: None, email })
            .collect()
    };
    let keep_html = change.body.is_none();
    Draft {
        to: change.to.map_or_else(|| body.header.to.clone(), plain),
        cc: change.cc.map_or_else(|| body.header.cc.clone(), plain),
        subject: change
            .subject
            .unwrap_or_else(|| body.header.subject.clone()),
        text: change
            .body
            .unwrap_or_else(|| body.text.clone().unwrap_or_default()),
        html: body.html.clone().filter(|_| keep_html),
        attachments,
        in_reply_to: body.header.in_reply_to.clone(),
        references: body.header.references.clone(),
        ..Draft::default()
    }
}

/// Saves the draft again with what `change` gives, in place of the old copy.
/// `refused` is asked about the draft just read; `Ok(false)` changed nothing.
pub(crate) async fn ask_change_draft(
    account: &str,
    folder: &str,
    uid: u32,
    change: AskDraftChange,
    refused: impl FnOnce(&AskDraft) -> bool,
) -> Result<bool, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        let account = load_account(account).await?;
        let draft = load(&account, folder, uid).await?;
        if refused(&draft) {
            return Ok(false);
        }
        let replaces = draft
            .body
            .header
            .message_id
            .clone()
            .ok_or(MailError::InvalidInput)?;
        let mut total = 0_usize;
        let mut attachments = Vec::with_capacity(draft.body.attachments.len());
        for info in &draft.body.attachments {
            let (info, data) = runtime()
                .engine
                .attachment(&account, folder, uid, info.part)
                .await?;
            let (filename, content_type) =
                draft_attachment(&info.filename, &info.content_type, &data)?;
            total = total.saturating_add(data.len());
            if total > MAX_DRAFT_BYTES {
                return Err(MailError::TooLarge);
            }
            attachments.push(OutgoingAttachment {
                filename,
                content_type,
                data,
            });
        }
        let next = changed(&draft.body, change, attachments);
        runtime()
            .engine
            .save_draft(&account, &next, Some(&replaces))
            .await?;
        Ok::<_, MailError>(true)
    }
    .await;
    log("ask_change_draft", outcome.is_ok());
    outcome.map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bcc_header_is_found_and_unfolded() {
        let raw = b"To: a@x.org\r\nBcc: b@x.org,\r\n c@x.org\r\nSubject: s\r\n\r\nBcc: no\r\n";
        assert_eq!(bcc_header(raw).as_deref(), Some("b@x.org, c@x.org"));
        assert_eq!(bcc_header(b"To: a@x.org\r\n\r\nBcc: no\r\n"), None);
    }
}
