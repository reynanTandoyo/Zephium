//! Fork-owned: the Mail work behind the AI tools for attachments
//! (`docs/fork-ai-tools.md`, T-1355). A child module of `mail.rs`. Bytes stay
//! here: the AI only ever gets names and sizes, and nothing logs a name.

use super::*;

fn ask_permit() -> Result<tokio::sync::SemaphorePermit<'static>, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)
}

/// A size as the card says it.
pub(crate) fn size_text(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Every file with its size, for one row of a card; `None` when there is none.
pub(crate) fn files_row(files: &[(String, usize)]) -> String {
    if files.is_empty() {
        return "None".to_owned();
    }
    files
        .iter()
        .map(|(name, size)| {
            let name: String = name.chars().filter(|c| !c.is_control()).take(120).collect();
            format!("{name} ({})", size_text(*size))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn outgoing(
    filename: &str,
    content_type: &str,
    data: Vec<u8>,
) -> Result<OutgoingAttachment, MailError> {
    let (filename, content_type) = draft_attachment(filename, content_type, &data)?;
    Ok(OutgoingAttachment {
        filename,
        content_type,
        data,
    })
}

/// The names and sizes of the attachments of one message.
pub(crate) async fn ask_file_list(
    account: &str,
    folder: &str,
    uid: u32,
) -> Result<Vec<(String, usize)>, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        folder_path_input(folder)?;
        let account = load_account(account).await?;
        let body = read_body(&account, folder, uid).await?;
        Ok::<_, MailError>(
            body.attachments
                .iter()
                .map(|info| (info.filename.clone(), info.size as usize))
                .collect::<Vec<_>>(),
        )
    }
    .await;
    log("ask_file_list", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The attachments of one message: all of them, or the one at `part`. The
/// limits of `mail_upload.rs` count before anything is read.
pub(crate) async fn ask_fetch_files(
    account: &str,
    folder: &str,
    uid: u32,
    part: Option<u32>,
) -> Result<Vec<OutgoingAttachment>, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        folder_path_input(folder)?;
        let account = load_account(account).await?;
        let body = read_body(&account, folder, uid).await?;
        let wanted: Vec<_> = body
            .attachments
            .iter()
            .filter(|info| part.is_none_or(|part| info.part == part))
            .collect();
        if part.is_some() && wanted.is_empty() {
            return Err(MailError::NotFound);
        }
        upload::files_fit(wanted.iter().map(|info| info.size as usize))?;
        let mut files = Vec::with_capacity(wanted.len());
        for info in wanted {
            let (info, data) = runtime()
                .engine
                .attachment(&account, folder, uid, info.part)
                .await?;
            files.push(outgoing(&info.filename, &info.content_type, data)?);
        }
        Ok(files)
    }
    .await;
    log("ask_fetch_files", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The size of a file on this computer, refused when it is not a plain file or
/// is too large. Blocking.
pub(crate) fn ask_file_size(path: &std::path::Path) -> Result<(String, usize), MailErrorV1> {
    let meta = std::fs::metadata(path).map_err(|_| MailErrorV1::NotFound)?;
    if !meta.is_file() {
        return Err(MailErrorV1::InvalidInput);
    }
    let size = usize::try_from(meta.len()).map_err(|_| MailErrorV1::TooLarge)?;
    upload::files_fit([size].into_iter())?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or(MailErrorV1::InvalidInput)?;
    Ok((name, size))
}

/// Reads one file the person picked or downloaded. Blocking.
pub(crate) fn ask_read_file(path: &std::path::Path) -> Result<OutgoingAttachment, MailErrorV1> {
    use std::io::Read as _;
    let (name, _) = ask_file_size(path)?;
    let mut data = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| MailErrorV1::NotFound)?
        .take(MAX_DRAFT_ATTACHMENT_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| MailErrorV1::Internal)?;
    outgoing(&name, content_type_for(&name), data).map_err(Into::into)
}

/// Largest attachment the AI may read as text.
const MAX_ASK_READ_BYTES: usize = 10 * 1024 * 1024;

/// One attachment as the AI sees it: never its bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct AskAttachment {
    pub(crate) part: u32,
    pub(crate) name: String,
    pub(crate) content_type: String,
    pub(crate) size: usize,
}

/// The attachments of one message.
pub(crate) async fn ask_attachments(
    account: &str,
    folder: &str,
    uid: u32,
) -> Result<Vec<AskAttachment>, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        folder_path_input(folder)?;
        let account = load_account(account).await?;
        let body = read_body(&account, folder, uid).await?;
        Ok::<_, MailError>(
            body.attachments
                .iter()
                .map(|info| AskAttachment {
                    part: info.part,
                    name: info.filename.clone(),
                    content_type: info.content_type.clone(),
                    size: info.size as usize,
                })
                .collect::<Vec<_>>(),
        )
    }
    .await;
    log("ask_attachments", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// What reading one attachment gave.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum AskAttachmentText {
    Text(String),
    /// Neither a text file nor a PDF.
    NotText,
    /// A PDF without a readable text layer.
    NoTextLayer,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TextKind {
    Pdf,
    Plain,
}

/// A PDF is known by its bytes; a text file by its type or its name.
fn text_kind(name: &str, content_type: &str, data: &[u8]) -> Option<TextKind> {
    if data.starts_with(b"%PDF-") {
        return Some(TextKind::Pdf);
    }
    let text = content_type.to_ascii_lowercase().starts_with("text/")
        || content_type_for(name).starts_with("text/");
    (text && !data.contains(&0)).then_some(TextKind::Plain)
}

/// The text of one text file or PDF of at most 10 MB. It is untrusted.
pub(crate) async fn ask_attachment_text(
    account: &str,
    folder: &str,
    uid: u32,
    part: u32,
) -> Result<AskAttachmentText, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        folder_path_input(folder)?;
        let account = load_account(account).await?;
        let body = read_body(&account, folder, uid).await?;
        let held = body
            .attachments
            .iter()
            .find(|info| info.part == part)
            .ok_or(MailError::NotFound)?;
        if held.size as usize > MAX_ASK_READ_BYTES {
            return Err(MailError::TooLarge);
        }
        let (info, data) = runtime()
            .engine
            .attachment(&account, folder, uid, part)
            .await?;
        if data.len() > MAX_ASK_READ_BYTES {
            return Err(MailError::TooLarge);
        }
        Ok::<_, MailError>(match text_kind(&info.filename, &info.content_type, &data) {
            Some(TextKind::Pdf) => zephium_app::work_context::pdf_text(data)
                .await
                .map_or(AskAttachmentText::NoTextLayer, AskAttachmentText::Text),
            Some(TextKind::Plain) => {
                AskAttachmentText::Text(String::from_utf8_lossy(&data).into_owned())
            }
            None => AskAttachmentText::NotText,
        })
    }
    .await;
    log("ask_attachment_text", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The names saved, and how many were left out.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct AskSaved {
    pub(crate) saved: Vec<String>,
    /// Files that can run or change the computer; never saved for the AI.
    pub(crate) unsafe_files: u32,
    pub(crate) failed: u32,
}

/// Whether a file of this name is kept out of the Downloads folder.
pub(crate) fn ask_unsafe_name(name: &str) -> bool {
    zephium_core::downloads::is_dangerous_file(&zephium_mail::mime::sanitize_filename(name))
}

/// Saves attachments into `dir` with cleaned names, never over a file that is
/// there. The body of `mail_save_attachments` without its folder window.
pub(crate) async fn ask_save_files(
    account: &str,
    folder: &str,
    uid: u32,
    parts: &[u32],
    dir: std::path::PathBuf,
) -> Result<AskSaved, MailErrorV1> {
    let _permit = ask_permit()?;
    if parts.is_empty() || parts.len() > MAX_SAVE_ALL {
        return Err(MailErrorV1::InvalidInput);
    }
    let outcome = async {
        folder_path_input(folder)?;
        let account = load_account(account).await?;
        let mut done = AskSaved::default();
        let mut taken = std::collections::HashSet::new();
        for &part in parts {
            let Ok((info, bytes)) = runtime()
                .engine
                .attachment(&account, folder, uid, part)
                .await
            else {
                done.failed += 1;
                continue;
            };
            if ask_unsafe_name(&info.filename) {
                done.unsafe_files += 1;
                continue;
            }
            let dir = dir.clone();
            let name = zephium_mail::mime::sanitize_filename(&info.filename);
            let wanted = taken_free_name(&name, &mut taken);
            let written = tokio::task::spawn_blocking(move || {
                let path = free_path(&dir, &wanted)?;
                write_new_attachment(&path, &bytes)?;
                Ok::<_, std::io::Error>(
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or(wanted),
                )
            })
            .await
            .map_err(|_| MailError::Internal)?;
            match written {
                Ok(name) => done.saved.push(name),
                Err(_) => done.failed += 1,
            }
        }
        Ok::<_, MailError>(done)
    }
    .await;
    log("ask_save_files", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Saves the draft again with `files` added. `refused` is asked about the draft
/// just read; `Ok(false)` changed nothing.
pub(crate) async fn ask_attach_files(
    account: &str,
    folder: &str,
    uid: u32,
    files: Vec<OutgoingAttachment>,
    refused: impl FnOnce(&ask_drafts::AskDraft) -> bool,
) -> Result<bool, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        let account = load_account(account).await?;
        let draft = ask_drafts::load(&account, folder, uid).await?;
        if refused(&draft) {
            return Ok(false);
        }
        let replaces = draft
            .body
            .header
            .message_id
            .clone()
            .ok_or(MailError::InvalidInput)?;
        let held = &draft.body.attachments;
        upload::files_fit(
            held.iter()
                .map(|info| info.size as usize)
                .chain(files.iter().map(|file| file.data.len())),
        )?;
        let mut attachments = Vec::with_capacity(held.len() + files.len());
        for info in held {
            let (info, data) = runtime()
                .engine
                .attachment(&account, folder, uid, info.part)
                .await?;
            attachments.push(outgoing(&info.filename, &info.content_type, data)?);
        }
        attachments.extend(files);
        let next = ask_drafts::changed(&draft.body, Default::default(), attachments);
        runtime()
            .engine
            .save_draft(&account, &next, Some(&replaces))
            .await?;
        Ok::<_, MailError>(true)
    }
    .await;
    log("ask_attach_files", outcome.is_ok());
    outcome.map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_row_names_every_file_with_its_size() {
        assert_eq!(files_row(&[]), "None");
        assert_eq!(
            files_row(&[("a.pdf".to_owned(), 2048), ("b\n.png".to_owned(), 3)]),
            "a.pdf (2 KB), b.png (3 B)"
        );
        assert_eq!(size_text(3 * 1024 * 1024), "3.0 MB");
    }

    #[test]
    fn only_text_files_and_pdfs_are_read_as_text() {
        let kind = |name, ctype, data: &[u8]| text_kind(name, ctype, data);
        assert_eq!(
            kind("a.bin", "application/octet-stream", b"%PDF-1.7"),
            Some(TextKind::Pdf)
        );
        assert_eq!(
            kind("a.csv", "application/octet-stream", b"a,b"),
            Some(TextKind::Plain)
        );
        assert_eq!(kind("a", "Text/HTML", b"<p>"), Some(TextKind::Plain));
        assert_eq!(kind("a.txt", "text/plain", b"a\0b"), None);
        assert_eq!(kind("a.zip", "application/zip", b"PK"), None);
        assert!(ask_unsafe_name("invoice.pdf.exe"));
        assert!(!ask_unsafe_name("invoice.pdf"));
    }

    #[test]
    fn a_file_on_disk_is_read_and_a_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.txt");
        std::fs::write(&path, b"hi").unwrap();
        assert_eq!(ask_file_size(&path).unwrap(), ("note.txt".to_owned(), 2));
        let file = ask_read_file(&path).unwrap();
        assert_eq!(
            (file.content_type.as_str(), file.data.as_slice()),
            ("text/plain", &b"hi"[..])
        );
        assert!(ask_file_size(dir.path()).is_err());
    }
}
