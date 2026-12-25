//! One authenticated IMAP session (T-0020, T-0032): folders with SPECIAL-USE
//! roles, header pages by UID range, bodies on demand, flags, move/copy,
//! `UID SEARCH` and IDLE. Every command runs under [`COMMAND_TIMEOUT`] and
//! every failure maps to [`MailError`] without server text.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_imap::imap_proto::types::{MailboxDatum, NameAttribute, Response, SectionPath, Status};
use async_imap::types::Flag;
use async_imap::{Client, Session};
use base64::Engine;
use futures::TryStreamExt;
use tokio::sync::Notify;
use tokio::time::timeout;

use crate::auth::{Credential, XOauth2};
use crate::bodystructure::{self, BodyPart, BodyStructureParts, PartKind, TransferEncoding};
use crate::error::{MailError, Result};
use crate::limits::{
    COMMAND_TIMEOUT, CONNECT_TIMEOUT, FETCH_DEADLINE, IDLE_RENEW, LIST_DEADLINE, MAX_ATTACHMENTS,
    MAX_ATTACHMENT_BYTES, MAX_BODY_TEXT_BYTES, MAX_FETCH_OVERHEAD_BYTES, MAX_FOLDERS,
    MAX_FOLDER_NAME_BYTES, MAX_HEADERS_REPLY_BYTES, MAX_HEADER_BYTES, MAX_INLINE_BYTES,
    MAX_INVITATION_BYTES, MAX_LIST_ANSWERS, MAX_MESSAGE_BYTES, MAX_PAGE, MAX_QUERY_BYTES,
    MAX_REPLY_BYTES, MAX_SEARCH_HITS, MAX_SEARCH_REPLY_BYTES,
};
use crate::metered::{Metered, ReadBudget};
use crate::mime;
use crate::model::{
    AttachmentInfo, Endpoint, FlagKind, Flags, Folder, FolderCounts, FolderRole, HeaderPage,
    InlineImage, MessageBody, MessageHeader, Security, WatchOutcome,
};
use crate::row_memory::{FolderRows, KnownRow};
use crate::transport::{BoxStream, Connector};
use crate::utf7;

/// The most UIDs one command names.
pub const MAX_UIDS_PER_COMMAND: usize = 1000;

/// UIDs per `UID STORE` / `UID EXPUNGE` when a whole folder is changed.
pub const STORE_CHUNK: usize = 500;

/// The header fields a list row is built from (T-405): who, what, when,
/// threading, the content type for the attachment mark, and the transfer
/// encoding the snippet is decoded with. `Received:`, `DKIM-Signature:` and
/// the like are never downloaded for the list.
pub const LIST_HEADER_FIELDS: &str = "FROM TO CC SUBJECT DATE MESSAGE-ID IN-REPLY-TO REFERENCES \
     CONTENT-TYPE CONTENT-TRANSFER-ENCODING MIME-VERSION LIST-ID";

/// The `UID FETCH` items of rows without their preview (T-1206): the server
/// answers these from its index, without opening each message's body.
const LIST_ROWS_QUERY: &str = concat!(
    "(UID FLAGS RFC822.SIZE INTERNALDATE BODY.PEEK[HEADER.FIELDS (",
    "FROM TO CC SUBJECT DATE MESSAGE-ID IN-REPLY-TO REFERENCES ",
    "CONTENT-TYPE CONTENT-TRANSFER-ENCODING MIME-VERSION LIST-ID",
    ")])"
);

/// The `UID FETCH` items of rows already known: only flags can change.
const LIST_FLAGS_QUERY: &str = "(UID FLAGS)";

/// The `UID FETCH` items of a header page with previews.
const LIST_FETCH_QUERY: &str = concat!(
    "(UID FLAGS RFC822.SIZE INTERNALDATE BODY.PEEK[HEADER.FIELDS (",
    "FROM TO CC SUBJECT DATE MESSAGE-ID IN-REPLY-TO REFERENCES ",
    "CONTENT-TYPE CONTENT-TRANSFER-ENCODING MIME-VERSION LIST-ID",
    ")] BODY.PEEK[TEXT]<0.1024>)"
);

/// What the server advertised.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Capabilities {
    /// `IDLE`.
    pub idle: bool,
    /// `MOVE`.
    pub move_ext: bool,
    /// `UIDPLUS` (needed for a safe `UID EXPUNGE`).
    pub uidplus: bool,
    /// `CONDSTORE`.
    pub condstore: bool,
    /// `LIST-STATUS` (RFC 5819): one `LIST` also returns every folder's counts.
    pub list_status: bool,
}

/// An authenticated session on one connection.
/// Per-phase durations (in milliseconds) for a header read (T-393).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Timings {
    /// Time spent connecting and authenticating (0 when an existing session was reused).
    pub connect_ms: u64,
    /// Time spent selecting the folder.
    pub select_ms: u64,
    /// Time spent fetching the headers.
    pub fetch_ms: u64,
    /// True when the engine reused an already-open IMAP session.
    pub reused: bool,
    /// Rows whose headers were fetched (T-1206).
    pub new_rows: u32,
    /// Rows already known, for which only the flags were fetched.
    pub known_rows: u32,
    /// Bytes the server sent for the fetches.
    pub bytes: u64,
}

/// One page of a folder, and which of its rows still lack a preview (T-1206).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ListRead {
    /// The page.
    pub page: HeaderPage,
    /// UIDs of rows read without the start of their body, newest first.
    pub bare: Vec<u32>,
}

/// Rows read with their previews.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PreviewRead {
    /// The complete rows.
    pub rows: Vec<MessageHeader>,
    /// Bytes the server sent for them.
    pub bytes: u64,
}

/// One authenticated IMAP connection.
pub struct ImapSession {
    session: Session<BoxStream>,
    caps: Capabilities,
    selected: Option<(String, bool)>,
    /// What this connection's server may still send for the current command.
    budget: Arc<ReadBudget>,
    last_timings: Timings,
    fresh: bool,
}

impl std::fmt::Debug for ImapSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ImapSession")
            .field("caps", &self.caps)
            .finish_non_exhaustive()
    }
}

async fn bounded<T>(
    future: impl std::future::Future<Output = async_imap::error::Result<T>>,
) -> Result<T> {
    Ok(timeout(COMMAND_TIMEOUT, future).await??)
}

/// A comma list of UIDs, or `InvalidInput` for none, zero or too many.
pub fn uid_set(uids: &[u32]) -> Result<String> {
    if uids.is_empty() || uids.len() > MAX_UIDS_PER_COMMAND || uids.contains(&0) {
        return Err(MailError::InvalidInput);
    }
    Ok(uids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(","))
}

/// The most `UID SEARCH` rounds one header page makes while it widens the
/// window over a sparsely numbered folder (T-972).
const MAX_PAGE_SEARCH_ROUNDS: u32 = 10;

/// Picks the page out of the sorted UIDs `found` in the window `low..=top` and
/// the cursor for the next one: the newest `limit` UIDs, oldest first, and
/// `Some(oldest UID of the page)` while older messages may remain (more were
/// found than taken, or the window did not reach UID 1). An empty find in a
/// window that stops above UID 1 keeps paging from `low`.
fn plan_page(found: &[u32], limit: u32, low: u32) -> (Vec<u32>, Option<u32>) {
    let take = found.len().min(limit as usize);
    let page = found[found.len() - take..].to_vec();
    let more = found.len() > take || low > 1;
    let cursor = page.first().copied().unwrap_or(low);
    (page, more.then_some(cursor))
}

fn folder_name_ok(path: &str) -> bool {
    !path.is_empty() && path.len() <= MAX_FOLDER_NAME_BYTES && !path.chars().any(char::is_control)
}

fn wire_name(path: &str) -> Result<String> {
    if !folder_name_ok(path) {
        return Err(MailError::InvalidInput);
    }
    Ok(utf7::encode(path))
}

/// Quotes a search string for the wire. Non-ASCII text relies on
/// `CHARSET UTF-8`, which the caller adds.
fn quote_search(text: &str) -> Result<String> {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_QUERY_BYTES
        || trimmed.chars().any(char::is_control)
    {
        return Err(MailError::InvalidInput);
    }
    let mut out = String::with_capacity(trimmed.len() + 2);
    out.push('"');
    for ch in trimmed.chars() {
        if ch == '"' || ch == '\\' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    Ok(out)
}

/// The `UID SEARCH` arguments for a query (T-700): each free word over
/// subject, sender and body, and the `from:`, `to:`, `subject:`,
/// `body:`, `has:attachment`, `before:` and `after:` operators of
/// [`crate::search_query`]. Every part must hold.
pub fn search_command(query: &str) -> Result<String> {
    let parsed = crate::search_query::parse(query)?;
    let mut parts = Vec::new();
    for word in &parsed.text {
        let quoted = quote_search(word)?;
        parts.push(format!(
            "OR SUBJECT {quoted} OR FROM {quoted} TEXT {quoted}"
        ));
    }
    for word in &parsed.from {
        parts.push(format!("FROM {}", quote_search(word)?));
    }
    for word in &parsed.to {
        let quoted = quote_search(word)?;
        parts.push(format!("OR TO {quoted} CC {quoted}"));
    }
    for word in &parsed.subject {
        parts.push(format!("SUBJECT {}", quote_search(word)?));
    }
    for word in &parsed.body {
        parts.push(format!("BODY {}", quote_search(word)?));
    }
    if parsed.has_attachment {
        // IMAP has no attachment key; a mixed multipart is the common form.
        parts.push("HEADER Content-Type \"multipart/mixed\"".to_owned());
    }
    if let Some(day) = parsed.before {
        parts.push(format!("BEFORE {}", day.imap()));
    }
    if let Some(day) = parsed.after {
        parts.push(format!("SINCE {}", day.imap()));
    }
    let body = parts.join(" ");
    let charset = if body.is_ascii() {
        ""
    } else {
        "CHARSET UTF-8 "
    };
    Ok(format!("{charset}{body}"))
}

// Folder names servers without SPECIAL-USE use for each role, lower case, in
// the 13 languages of the app (en, de, es, fr, it, ja, ko, pt-BR, ru, tr, uk,
// zh-CN, zh-TW). The last path segment is compared.
const SENT_NAMES: &[&str] = &[
    "sent",
    "sent items",
    "sent mail",
    "sent messages",
    "gesendet",
    "gesendete elemente",
    "gesendete objekte",
    "enviados",
    "enviado",
    "elementos enviados",
    "mensajes enviados",
    "envoyés",
    "envoyes",
    "éléments envoyés",
    "messages envoyés",
    "posta inviata",
    "inviati",
    "inviata",
    "elementi inviati",
    "送信済み",
    "送信済みアイテム",
    "送信済みメッセージ",
    "보낸 편지함",
    "보낸편지함",
    "보낸 메일함",
    "itens enviados",
    "mensagens enviadas",
    "enviadas",
    "отправленные",
    "отправленные элементы",
    "gönderilmiş öğeler",
    "gönderilen öğeler",
    "gönderilenler",
    "gönderilmiş",
    "надіслані",
    "відправлені",
    "已发送",
    "已发送邮件",
    "寄件備份",
    "已傳送",
    "已傳送郵件",
];
const DRAFT_NAMES: &[&str] = &[
    "drafts",
    "draft",
    "entwürfe",
    "entwurf",
    "borradores",
    "borrador",
    "brouillons",
    "brouillon",
    "bozze",
    "bozza",
    "下書き",
    "임시 보관함",
    "임시보관함",
    "임시 저장",
    "rascunhos",
    "rascunho",
    "черновики",
    "taslaklar",
    "taslak",
    "чернетки",
    "草稿",
    "草稿箱",
    "草稿匣",
];
const TRASH_NAMES: &[&str] = &[
    "trash",
    "deleted items",
    "deleted messages",
    "bin",
    "papierkorb",
    "gelöschte elemente",
    "gelöschte objekte",
    "gelöscht",
    "papelera",
    "elementos eliminados",
    "eliminados",
    "mensajes eliminados",
    "corbeille",
    "éléments supprimés",
    "supprimés",
    "messages supprimés",
    "cestino",
    "posta eliminata",
    "elementi eliminati",
    "ごみ箱",
    "削除済みアイテム",
    "削除済み",
    "휴지통",
    "지운 편지함",
    "삭제된 항목",
    "lixeira",
    "itens excluídos",
    "itens eliminados",
    "excluídos",
    "lixo",
    "корзина",
    "удалённые",
    "удаленные",
    "удалённые элементы",
    "çöp kutusu",
    "silinmiş öğeler",
    "silinen öğeler",
    "çöp",
    "кошик",
    "видалені",
    "已删除",
    "已删除邮件",
    "已删除项目",
    "废纸篓",
    "回收站",
    "垃圾桶",
    "已刪除",
    "已刪除郵件",
    "刪除的郵件",
    "資源回收筒",
];
const ARCHIVE_NAMES: &[&str] = &[
    "archive",
    "archives",
    "archiv",
    "archivo",
    "archivados",
    "archivés",
    "archivio",
    "アーカイブ",
    "보관함",
    "보관 메일함",
    "arquivo",
    "arquivados",
    "arquivo morto",
    "архив",
    "arşiv",
    "архів",
    "归档",
    "存档",
    "封存",
    "封存郵件",
    "歸檔",
];
const JUNK_NAMES: &[&str] = &[
    "junk",
    "spam",
    "junk e-mail",
    "junk-e-mail",
    "bulk mail",
    "correo no deseado",
    "no deseado",
    "courrier indésirable",
    "indésirables",
    "pourriel",
    "posta indesiderata",
    "indesiderata",
    "迷惑メール",
    "スパム",
    "스팸",
    "스팸 메일함",
    "정크 메일",
    "lixo eletrônico",
    "lixo eletronico",
    "нежелательная почта",
    "спам",
    "gereksiz",
    "gereksiz e-posta",
    "önemsiz",
    "небажана пошта",
    "垃圾邮件",
    "垃圾箱",
    "垃圾郵件",
    "垃圾信件",
];

fn role_from_name(path: &str) -> FolderRole {
    let last = path
        .rsplit(['/', '.', '\\'])
        .next()
        .unwrap_or(path)
        .trim()
        .to_lowercase();
    let last = last.as_str();
    if last == "inbox" {
        FolderRole::Inbox
    } else if SENT_NAMES.contains(&last) {
        FolderRole::Sent
    } else if DRAFT_NAMES.contains(&last) {
        FolderRole::Drafts
    } else if TRASH_NAMES.contains(&last) {
        FolderRole::Trash
    } else if ARCHIVE_NAMES.contains(&last) {
        FolderRole::Archive
    } else if JUNK_NAMES.contains(&last) {
        FolderRole::Junk
    } else {
        FolderRole::Other
    }
}

fn role_from_attributes(attributes: &[NameAttribute<'_>]) -> Option<FolderRole> {
    attributes.iter().find_map(|attribute| match attribute {
        NameAttribute::Sent => Some(FolderRole::Sent),
        NameAttribute::Drafts => Some(FolderRole::Drafts),
        NameAttribute::Trash => Some(FolderRole::Trash),
        NameAttribute::Archive => Some(FolderRole::Archive),
        NameAttribute::Junk => Some(FolderRole::Junk),
        _ => None,
    })
}

/// The key a folder's counts are kept under: its name, with INBOX in one
/// spelling whatever case the server used.
fn status_key(name: &str) -> String {
    if name.eq_ignore_ascii_case("INBOX") {
        "INBOX".to_owned()
    } else {
        name.to_owned()
    }
}

fn apply_status(folder: &mut Folder, status: &async_imap::types::Mailbox) {
    folder.apply_counts(&counts_of(&folder.path, status));
}

/// The folders one `LIST` answer has named so far, bounded.
#[derive(Default)]
struct Listed {
    folders: Vec<Folder>,
    seen: HashSet<String>,
    /// Every wire name listed, kept or not, by [`status_key`].
    wires: HashSet<String>,
    answers: usize,
    statuses: usize,
}

impl Listed {
    /// Counts one `LIST` line. Past the cap the rest is read and dropped, but
    /// only so far: a list that never ends is a broken or hostile server.
    fn answer(&mut self) -> Result<()> {
        self.answers += 1;
        if self.answers > MAX_LIST_ANSWERS {
            return Err(MailError::Protocol);
        }
        Ok(())
    }

    /// Counts one `STATUS` line of a combined answer, with its own cap.
    fn status_answer(&mut self) -> Result<()> {
        self.statuses += 1;
        if self.statuses > MAX_LIST_ANSWERS {
            return Err(MailError::Protocol);
        }
        Ok(())
    }

    /// Adds the folder a `LIST` line names, unless it is past [`MAX_FOLDERS`],
    /// cannot be decoded, is not a valid name or was listed already.
    fn push(&mut self, wire: &str, delimiter: Option<&str>, attributes: &[NameAttribute<'_>]) {
        self.wires.insert(status_key(wire));
        if self.folders.len() >= MAX_FOLDERS {
            return;
        }
        let Some(path) = utf7::decode(wire) else {
            return;
        };
        if !folder_name_ok(&path) || !self.seen.insert(path.clone()) {
            return;
        }
        let delimiter = delimiter.and_then(|d| d.chars().next());
        let display = match delimiter {
            Some(d) => path.rsplit(d).next().unwrap_or(&path).to_owned(),
            None => path.clone(),
        };
        let announced = role_from_attributes(attributes);
        let special_use = announced.is_some() && !path.eq_ignore_ascii_case("INBOX");
        let role = if path.eq_ignore_ascii_case("INBOX") {
            FolderRole::Inbox
        } else {
            announced.unwrap_or_else(|| role_from_name(&path))
        };
        let selectable = !attributes
            .iter()
            .any(|attribute| matches!(attribute, NameAttribute::NoSelect));
        self.folders.push(Folder {
            path,
            name: display,
            delimiter,
            role,
            special_use,
            unread: 0,
            total: 0,
            uid_validity: None,
            uid_next: None,
            highest_modseq: None,
            selectable,
            counts_known: true,
        });
    }
}

fn counts_of(path: &str, status: &async_imap::types::Mailbox) -> FolderCounts {
    FolderCounts {
        path: path.to_owned(),
        unread: status.unseen.unwrap_or(0),
        total: status.exists,
        uid_validity: status.uid_validity,
        uid_next: status.uid_next,
        highest_modseq: status.highest_modseq,
    }
}

fn flags_of<'a>(flags: impl Iterator<Item = Flag<'a>>) -> Flags {
    let mut out = Flags::default();
    for flag in flags {
        match flag {
            Flag::Seen => out.seen = true,
            Flag::Flagged => out.flagged = true,
            Flag::Answered => out.answered = true,
            Flag::Draft => out.draft = true,
            Flag::Deleted => out.deleted = true,
            _ => {}
        }
    }
    out
}

impl ImapSession {
    /// Connects, reads the greeting and authenticates: `LOGIN` for a
    /// password, `AUTHENTICATE XOAUTH2` for a bearer token.
    pub async fn connect(
        connector: &dyn Connector,
        endpoint: &Endpoint,
        username: &str,
        credential: &Credential,
    ) -> Result<Self> {
        let connect_started = std::time::Instant::now();
        let stream = timeout(CONNECT_TIMEOUT * 2, connector.connect(endpoint)).await??;
        // Every byte the server sends is counted; see `metered`.
        let budget = ReadBudget::new(MAX_REPLY_BYTES);
        let stream: BoxStream = Box::new(Metered::new(stream, budget.clone()));
        let mut client = Client::new(stream);
        if endpoint.security == Security::Tls {
            // STARTTLS connectors consumed the greeting before upgrading.
            timeout(CONNECT_TIMEOUT, client.read_response())
                .await?
                .map_err(|_| MailError::Offline)?
                .ok_or(MailError::Offline)?;
        }
        let attempt = match credential {
            Credential::Password(password) => {
                timeout(COMMAND_TIMEOUT, client.login(username, password.as_str())).await?
            }
            Credential::Bearer(token) => {
                let responder = XOauth2::new(username, token)?;
                timeout(COMMAND_TIMEOUT, client.authenticate("XOAUTH2", responder)).await?
            }
        };
        let session = match attempt {
            Ok(session) => session,
            Err((async_imap::error::Error::No(_) | async_imap::error::Error::Bad(_), _)) => {
                return Err(MailError::AuthFailed)
            }
            Err((error, _)) => return Err(error.into()),
        };
        let mut session = Self {
            session,
            caps: Capabilities::default(),
            selected: None,
            budget,
            last_timings: Timings::default(),
            fresh: true,
        };
        session.arm(MAX_REPLY_BYTES);
        let caps = bounded(session.session.capabilities()).await?;
        session.caps = Capabilities {
            idle: caps.has_str("IDLE"),
            move_ext: caps.has_str("MOVE"),
            uidplus: caps.has_str("UIDPLUS"),
            condstore: caps.has_str("CONDSTORE"),
            list_status: caps.has_str("LIST-STATUS"),
        };
        session.last_timings.connect_ms =
            u64::try_from(connect_started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(session)
    }

    /// Timings recorded for the most recent header read on this session.
    #[must_use]
    pub fn last_timings(&self) -> Timings {
        self.last_timings
    }

    /// What the server advertised at login.
    #[must_use]
    pub fn capabilities(&self) -> Capabilities {
        self.caps
    }

    /// Starts a command: the server may send `limit` more bytes for it.
    fn arm(&self, limit: u64) {
        self.budget.arm(limit);
    }

    /// True once the server sent more than a command allows. The stream is
    /// then out of step with the client, so the connection must be dropped.
    #[must_use]
    pub fn is_poisoned(&self) -> bool {
        self.budget.tripped()
    }

    fn drain_unsolicited(&mut self) {
        while self.session.unsolicited_responses.try_recv().is_ok() {}
    }

    /// Keeps the connection alive and surfaces a dropped one.
    pub async fn noop(&mut self) -> Result<()> {
        self.arm(MAX_REPLY_BYTES);
        let result = bounded(self.session.noop()).await;
        self.drain_unsolicited();
        result
    }

    /// Logs out, ignoring failures.
    pub async fn logout(mut self) {
        let _ = timeout(COMMAND_TIMEOUT, self.session.logout()).await;
    }

    async fn select(&mut self, path: &str, write: bool) -> Result<async_imap::types::Mailbox> {
        let wire = wire_name(path)?;
        self.arm(MAX_REPLY_BYTES);
        let result = if write {
            bounded(self.session.select(&wire)).await
        } else {
            bounded(self.session.examine(&wire)).await
        };
        self.drain_unsolicited();
        match result {
            // A server must report UIDVALIDITY on SELECT. Its absence means the
            // stream ended mid-command, which must read as a dead connection and
            // never as an empty folder.
            Ok(mailbox) if mailbox.uid_validity.is_none() => {
                self.selected = None;
                Err(MailError::Offline)
            }
            Ok(mailbox) => {
                self.selected = Some((path.to_owned(), write));
                Ok(mailbox)
            }
            Err(error) => {
                self.selected = None;
                Err(if error == MailError::ServerRejected {
                    MailError::NotFound
                } else {
                    error
                })
            }
        }
    }

    /// Lists folders with roles; `with_status` adds unread and totals. A
    /// server with `LIST-STATUS` answers both in one command (T-402); any
    /// other gets one `STATUS` per folder after the `LIST`.
    pub async fn list_folders(&mut self, with_status: bool) -> Result<Vec<Folder>> {
        let mut listed = Listed::default();
        let items = if self.caps.condstore {
            "(MESSAGES UNSEEN UIDNEXT UIDVALIDITY HIGHESTMODSEQ)"
        } else {
            "(MESSAGES UNSEEN UIDNEXT UIDVALIDITY)"
        };
        self.arm(MAX_REPLY_BYTES);
        let mut counts = None;
        if with_status && self.caps.list_status {
            counts = timeout(LIST_DEADLINE, self.list_with_status(items, &mut listed)).await??;
            if counts.is_none() {
                // Advertised but refused: the tagged answer kept the stream in
                // step, so the plain listing below still works.
                listed = Listed::default();
                self.arm(MAX_REPLY_BYTES);
            }
        }
        if counts.is_none() {
            let listing = async {
                let names = timeout(COMMAND_TIMEOUT, self.session.list(Some(""), Some("*")))
                    .await?
                    .map_err(MailError::from)?;
                futures::pin_mut!(names);
                while let Some(name) = timeout(COMMAND_TIMEOUT, names.try_next())
                    .await?
                    .map_err(MailError::from)?
                {
                    listed.answer()?;
                    listed.push(name.name(), name.delimiter(), name.attributes());
                }
                Ok::<(), MailError>(())
            };
            timeout(LIST_DEADLINE, listing).await??;
        }
        self.drain_unsolicited();
        let mut folders = listed.folders;
        // A second folder claiming a unique role loses it, so each role has one owner.
        let mut claimed = HashSet::new();
        for folder in &mut folders {
            if folder.role != FolderRole::Other && !claimed.insert(folder.role) {
                folder.role = FolderRole::Other;
                folder.special_use = false;
            }
        }
        if let Some(counts) = &counts {
            for folder in folders.iter_mut().filter(|folder| folder.selectable) {
                if let Some(status) = counts.get(&status_key(&folder.path)) {
                    apply_status(folder, status);
                }
            }
        } else if with_status {
            for folder in folders.iter_mut().filter(|folder| folder.selectable) {
                // Without LIST-STATUS one STATUS per folder costs a round trip
                // each: only folders with a role (INBOX among them) are counted
                // now; labels are counted later (T-403).
                if folder.role == FolderRole::Other {
                    folder.counts_known = false;
                    continue;
                }
                let wire = wire_name(&folder.path)?;
                self.arm(MAX_REPLY_BYTES);
                if let Ok(status) = bounded(self.session.status(&wire, items)).await {
                    apply_status(folder, &status);
                }
            }
            self.drain_unsolicited();
        }
        Ok(folders)
    }

    /// One `STATUS` per path, for counts the folder list left out. A folder
    /// the server refuses (it was removed meanwhile) or a name that is not
    /// valid is skipped; a broken connection fails the whole call.
    pub async fn folder_counts(&mut self, paths: &[String]) -> Result<Vec<FolderCounts>> {
        let items = if self.caps.condstore {
            "(MESSAGES UNSEEN UIDNEXT UIDVALIDITY HIGHESTMODSEQ)"
        } else {
            "(MESSAGES UNSEEN UIDNEXT UIDVALIDITY)"
        };
        let mut out = Vec::with_capacity(paths.len());
        for path in paths {
            let Ok(wire) = wire_name(path) else {
                continue;
            };
            self.arm(MAX_REPLY_BYTES);
            match bounded(self.session.status(&wire, items)).await {
                Ok(status) => out.push(counts_of(path, &status)),
                Err(MailError::ServerRejected | MailError::NotFound) => {}
                Err(error) => {
                    self.drain_unsolicited();
                    return Err(error);
                }
            }
        }
        self.drain_unsolicited();
        Ok(out)
    }

    /// `LIST "" "*" RETURN (STATUS ...)`: reads the `LIST` lines into
    /// `listed` and returns each folder's counts by [`status_key`], or `None`
    /// when the server refused the command with a tagged `NO` or `BAD`. A
    /// `STATUS` for a folder the listing has not named is a broken answer.
    async fn list_with_status(
        &mut self,
        items: &str,
        listed: &mut Listed,
    ) -> Result<Option<HashMap<String, async_imap::types::Mailbox>>> {
        use async_imap::imap_proto::{MailboxDatum, Response, Status, StatusAttribute};

        let tag = timeout(
            COMMAND_TIMEOUT,
            self.session
                .run_command(format!("LIST \"\" \"*\" RETURN (STATUS {items})")),
        )
        .await?
        .map_err(MailError::from)?;
        let mut counts: HashMap<String, async_imap::types::Mailbox> = HashMap::new();
        loop {
            let response = timeout(COMMAND_TIMEOUT, self.session.read_response())
                .await?
                .map_err(|error| MailError::from(async_imap::error::Error::Io(error)))?
                .ok_or(MailError::Offline)?;
            match response.parsed() {
                Response::Done {
                    tag: done, status, ..
                } if *done == tag => {
                    return match status {
                        Status::Ok => Ok(Some(counts)),
                        Status::No | Status::Bad => Ok(None),
                        _ => Err(MailError::Protocol),
                    };
                }
                Response::MailboxData(MailboxDatum::List {
                    name_attributes,
                    delimiter,
                    name,
                }) => {
                    listed.answer()?;
                    listed.push(name, delimiter.as_deref(), name_attributes);
                }
                Response::MailboxData(MailboxDatum::Status { mailbox, status }) => {
                    listed.status_answer()?;
                    // RFC 5819: a folder's STATUS follows its own LIST line.
                    if !listed.wires.contains(&status_key(mailbox)) {
                        return Err(MailError::Protocol);
                    }
                    let Some(path) = utf7::decode(mailbox) else {
                        continue;
                    };
                    let entry = counts.entry(status_key(&path)).or_default();
                    for attribute in status {
                        match attribute {
                            StatusAttribute::Messages(exists) => entry.exists = *exists,
                            StatusAttribute::Unseen(unseen) => entry.unseen = Some(*unseen),
                            StatusAttribute::UidNext(next) => entry.uid_next = Some(*next),
                            StatusAttribute::UidValidity(validity) => {
                                entry.uid_validity = Some(*validity);
                            }
                            StatusAttribute::HighestModSeq(modseq) => {
                                entry.highest_modseq = Some(*modseq);
                            }
                            _ => {}
                        }
                    }
                }
                // Anything else (EXISTS, a BYE before the stream ends) is not
                // part of the listing; a dropped stream ends the loop above.
                _ => {}
            }
        }
    }

    async fn fetch_headers(&mut self, query: &str, uids: &[u32]) -> Result<Vec<MessageHeader>> {
        let set = uid_set(uids)?;
        let low = uids.iter().copied().min().unwrap_or(0);
        let high = uids.iter().copied().max().unwrap_or(0);
        let mut rows: Vec<MessageHeader> = Vec::new();
        self.arm(MAX_HEADERS_REPLY_BYTES);
        let fetching = async {
            let stream = timeout(COMMAND_TIMEOUT, self.session.uid_fetch(&set, query))
                .await?
                .map_err(MailError::from)?;
            futures::pin_mut!(stream);
            let mut answers = 0usize;
            while let Some(fetch) = timeout(COMMAND_TIMEOUT, stream.try_next())
                .await?
                .map_err(MailError::from)?
            {
                // The range names at most one page; far more rows than that
                // (or an unbounded number of them) means a hostile server.
                answers += 1;
                if answers > MAX_PAGE as usize * 4 {
                    return Err(MailError::Protocol);
                }
                let Some(uid) = fetch.uid else { continue };
                if uid < low || uid > high || rows.len() >= MAX_PAGE as usize * 2 {
                    continue;
                }
                let Some(header) = fetch.header() else {
                    continue;
                };
                let Ok(mut parsed) = mime::parse_list_header(header, fetch.text()) else {
                    continue;
                };
                parsed.uid = uid;
                parsed.flags = flags_of(fetch.flags());
                parsed.size = fetch.size.unwrap_or(0);
                if parsed.date.is_none() {
                    parsed.date = fetch.internal_date().map(|date| date.timestamp());
                }
                rows.push(parsed);
            }
            Ok::<(), MailError>(())
        };
        timeout(LIST_DEADLINE, fetching).await??;
        self.drain_unsolicited();
        rows.sort_by_key(|row| std::cmp::Reverse(row.uid));
        rows.dedup_by_key(|row| row.uid);
        Ok(rows)
    }

    /// The current flags of `uids` in the selected folder. A UID the server
    /// does not answer for is gone and left out.
    async fn fetch_flags(&mut self, uids: &[u32]) -> Result<HashMap<u32, Flags>> {
        let set = uid_set(uids)?;
        let asked: HashSet<u32> = uids.iter().copied().collect();
        let mut found = HashMap::with_capacity(uids.len());
        self.arm(MAX_REPLY_BYTES);
        let fetching = async {
            let stream = timeout(
                COMMAND_TIMEOUT,
                self.session.uid_fetch(&set, LIST_FLAGS_QUERY),
            )
            .await?
            .map_err(MailError::from)?;
            futures::pin_mut!(stream);
            let mut answers = 0usize;
            while let Some(fetch) = timeout(COMMAND_TIMEOUT, stream.try_next())
                .await?
                .map_err(MailError::from)?
            {
                answers += 1;
                if answers > MAX_PAGE as usize * 4 {
                    return Err(MailError::Protocol);
                }
                if let Some(uid) = fetch.uid.filter(|uid| asked.contains(uid)) {
                    found.insert(uid, flags_of(fetch.flags()));
                }
            }
            Ok::<(), MailError>(())
        };
        timeout(LIST_DEADLINE, fetching).await??;
        self.drain_unsolicited();
        Ok(found)
    }

    /// The rows of `uids` with their previews. [`MailError::NotFound`] when
    /// the folder no longer has the UIDVALIDITY the UIDs belong to.
    pub async fn preview_rows(
        &mut self,
        folder: &str,
        uid_validity: u32,
        uids: &[u32],
    ) -> Result<PreviewRead> {
        let mailbox = self.select(folder, false).await?;
        if mailbox.uid_validity != Some(uid_validity) {
            return Err(MailError::NotFound);
        }
        let rows = self.fetch_headers(LIST_FETCH_QUERY, uids).await?;
        Ok(PreviewRead {
            rows,
            bytes: self.budget.used(),
        })
    }

    /// One page of headers with previews, all read from the server: see
    /// [`Self::list_page`].
    pub async fn headers(
        &mut self,
        folder: &str,
        before_uid: Option<u32>,
        limit: u32,
    ) -> Result<HeaderPage> {
        self.list_page(folder, before_uid, limit, None, true)
            .await
            .map(|read| read.page)
    }

    /// One page of headers, newest first. `before_uid` is exclusive; pass the
    /// previous page's `next_before` to continue.
    ///
    /// The page is made of the real UIDs below `before_uid`, not of a fixed
    /// UID window (T-972): servers such as Outlook number messages sparsely,
    /// so `limit` consecutive UIDs may hold one message. A `UID SEARCH` finds
    /// the UIDs in a window that starts at `limit` wide and grows eightfold per
    /// round (at most [`MAX_PAGE_SEARCH_ROUNDS`] rounds) until `limit` of them
    /// are found or UID 1 is reached; the newest `limit` are fetched by UID.
    /// `next_before` is the oldest UID of the page while older messages may
    /// remain, or `None` at the end of the folder. A page can be empty with a
    /// cursor when a very wide gap held nothing; the caller asks again.
    ///
    /// Rows in `known` (of the same UIDVALIDITY) only have their flags read
    /// again (T-1206). New rows come without a preview unless `previews`; with
    /// it, a known row that lacks its preview is read again too.
    pub async fn list_page(
        &mut self,
        folder: &str,
        before_uid: Option<u32>,
        limit: u32,
        known: Option<&FolderRows>,
        previews: bool,
    ) -> Result<ListRead> {
        let reused = !self.fresh;
        let connect_ms = if self.fresh {
            self.fresh = false;
            self.last_timings.connect_ms
        } else {
            0
        };
        let select_started = std::time::Instant::now();
        let mailbox = self.select(folder, false).await?;
        let limit = limit.clamp(1, MAX_PAGE);
        let ceiling = mailbox
            .uid_next
            .map_or(u32::MAX, |next| next.saturating_sub(1));
        let top = before_uid.map_or(ceiling, |before| before.saturating_sub(1).min(ceiling));
        if mailbox.exists == 0 || top == 0 {
            let select_ms = u64::try_from(select_started.elapsed().as_millis()).unwrap_or(u64::MAX);
            self.last_timings = Timings {
                connect_ms,
                select_ms,
                reused,
                ..Timings::default()
            };
            return Ok(ListRead {
                page: HeaderPage {
                    messages: Vec::new(),
                    next_before: None,
                    uid_validity: mailbox.uid_validity,
                    total: mailbox.exists,
                },
                bare: Vec::new(),
            });
        }
        // The searches count toward the select phase: they only locate UIDs.
        let mut span = limit;
        let mut low = top;
        let mut found: Vec<u32> = Vec::new();
        for _ in 0..MAX_PAGE_SEARCH_ROUNDS {
            low = top.saturating_sub(span - 1).max(1);
            found = self.search_uids(&format!("UID {low}:{top}")).await?;
            // A server that answers outside the asked range is not trusted.
            found.retain(|uid| (low..=top).contains(uid));
            if found.len() >= limit as usize || low == 1 {
                break;
            }
            span = span.saturating_mul(8);
        }
        let select_ms = u64::try_from(select_started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (page, next_before) = plan_page(&found, limit, low);
        if page.is_empty() {
            self.last_timings = Timings {
                connect_ms,
                select_ms,
                reused,
                ..Timings::default()
            };
            return Ok(ListRead {
                page: HeaderPage {
                    messages: Vec::new(),
                    next_before,
                    uid_validity: mailbox.uid_validity,
                    total: mailbox.exists,
                },
                bare: Vec::new(),
            });
        }
        let fetch_started = std::time::Instant::now();
        let known = known.filter(|known| mailbox.uid_validity == Some(known.uid_validity));
        let known_row = |uid: &u32| -> Option<&KnownRow> {
            known
                .and_then(|known| known.rows.get(uid))
                .filter(|row| row.previewed || !previews)
        };
        let (old, new): (Vec<u32>, Vec<u32>) =
            page.iter().partition(|uid| known_row(uid).is_some());
        let mut messages = Vec::with_capacity(page.len());
        let mut bytes = 0u64;
        if !new.is_empty() {
            let query = if previews {
                LIST_FETCH_QUERY
            } else {
                LIST_ROWS_QUERY
            };
            messages = self.fetch_headers(query, &new).await?;
            bytes = bytes.saturating_add(self.budget.used());
        }
        let mut bare: Vec<u32> = if previews {
            Vec::new()
        } else {
            messages.iter().map(|row| row.uid).collect()
        };
        if !old.is_empty() {
            let flags = self.fetch_flags(&old).await?;
            bytes = bytes.saturating_add(self.budget.used());
            for uid in &old {
                let (Some(row), Some(flags)) = (known_row(uid), flags.get(uid)) else {
                    continue;
                };
                if !row.previewed {
                    bare.push(*uid);
                }
                messages.push(MessageHeader {
                    flags: *flags,
                    ..row.header.clone()
                });
            }
        }
        messages.sort_by_key(|row| std::cmp::Reverse(row.uid));
        bare.sort_unstable_by_key(|uid| std::cmp::Reverse(*uid));
        let fetch_ms = u64::try_from(fetch_started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.last_timings = Timings {
            connect_ms,
            select_ms,
            fetch_ms,
            reused,
            new_rows: u32::try_from(new.len()).unwrap_or(u32::MAX),
            known_rows: u32::try_from(old.len()).unwrap_or(u32::MAX),
            bytes,
        };
        Ok(ListRead {
            page: HeaderPage {
                messages,
                next_before,
                uid_validity: mailbox.uid_validity,
                total: mailbox.exists,
            },
            bare,
        })
    }

    /// The raw bytes of one message. Refuses before downloading when the
    /// server reports a size over [`MAX_MESSAGE_BYTES`], and does not trust
    /// that report: the download itself is cut off past the same bound.
    pub async fn fetch_raw(&mut self, folder: &str, uid: u32) -> Result<Vec<u8>> {
        if uid == 0 {
            return Err(MailError::InvalidInput);
        }
        self.select(folder, false).await?;
        let mut size = None;
        self.arm(MAX_REPLY_BYTES);
        {
            let stream = timeout(
                COMMAND_TIMEOUT,
                self.session.uid_fetch(uid.to_string(), "(UID RFC822.SIZE)"),
            )
            .await?
            .map_err(MailError::from)?;
            futures::pin_mut!(stream);
            while let Some(fetch) = timeout(COMMAND_TIMEOUT, stream.try_next())
                .await?
                .map_err(MailError::from)?
            {
                if fetch.uid == Some(uid) {
                    size = fetch.size;
                }
            }
        }
        let size = size.ok_or(MailError::NotFound)?;
        if size as usize > MAX_MESSAGE_BYTES {
            return Err(MailError::TooLarge);
        }
        let mut raw = None;
        self.arm(MAX_MESSAGE_BYTES as u64 + MAX_FETCH_OVERHEAD_BYTES);
        let downloading = async {
            let stream = timeout(
                COMMAND_TIMEOUT * 4,
                self.session.uid_fetch(uid.to_string(), "(UID BODY.PEEK[])"),
            )
            .await?
            .map_err(MailError::from)?;
            futures::pin_mut!(stream);
            while let Some(fetch) = timeout(COMMAND_TIMEOUT * 4, stream.try_next())
                .await?
                .map_err(MailError::from)?
            {
                if fetch.uid == Some(uid) {
                    raw = fetch.body().map(<[u8]>::to_vec);
                }
            }
            Ok::<(), MailError>(())
        };
        let downloaded = timeout(FETCH_DEADLINE, downloading).await;
        // A server that sent more than it promised: too large, not a
        // protocol error. The connection is dropped through `is_poisoned`.
        if self.is_poisoned() {
            return Err(MailError::TooLarge);
        }
        downloaded??;
        self.drain_unsolicited();
        let raw = raw.ok_or(MailError::NotFound)?;
        if raw.len() > MAX_MESSAGE_BYTES {
            return Err(MailError::TooLarge);
        }
        Ok(raw)
    }

    /// Queries `BODYSTRUCTURE` for one message and walks it within strict bounds.
    pub async fn fetch_body_structure(
        &mut self,
        folder: &str,
        uid: u32,
    ) -> Result<Option<BodyStructureParts>> {
        if uid == 0 {
            return Err(MailError::InvalidInput);
        }
        self.select(folder, false).await?;
        self.arm(MAX_REPLY_BYTES);
        let mut parsed = None;
        {
            let stream = timeout(
                COMMAND_TIMEOUT,
                self.session
                    .uid_fetch(uid.to_string(), "(UID BODYSTRUCTURE)"),
            )
            .await?
            .map_err(MailError::from)?;
            futures::pin_mut!(stream);
            while let Some(fetch) = timeout(COMMAND_TIMEOUT, stream.try_next())
                .await?
                .map_err(MailError::from)?
            {
                if fetch.uid == Some(uid) {
                    if let Some(bs) = fetch.bodystructure() {
                        parsed = Some(bodystructure::extract_parts(bs));
                    }
                }
            }
        }
        self.drain_unsolicited();
        Ok(parsed)
    }

    /// Fetches one bounded `BODY.PEEK[<section>]` part for `uid` in `folder`.
    pub async fn fetch_part(
        &mut self,
        folder: &str,
        uid: u32,
        section: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>> {
        if uid == 0 || max_bytes == 0 || !is_valid_section(section) {
            return Err(MailError::InvalidInput);
        }
        self.select(folder, false).await?;
        self.fetch_part_selected(uid, section, max_bytes).await
    }

    async fn fetch_part_selected(
        &mut self,
        uid: u32,
        section: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>> {
        let mut raw = None;
        self.arm(max_bytes as u64 + MAX_FETCH_OVERHEAD_BYTES);
        let query = format!("(UID BODY.PEEK[{section}])");
        let downloading = async {
            let stream = timeout(
                COMMAND_TIMEOUT * 4,
                self.session.uid_fetch(uid.to_string(), &query),
            )
            .await?
            .map_err(MailError::from)?;
            futures::pin_mut!(stream);
            while let Some(fetch) = timeout(COMMAND_TIMEOUT * 4, stream.try_next())
                .await?
                .map_err(MailError::from)?
            {
                if fetch.uid == Some(uid) {
                    raw = extract_section_bytes(&fetch, section);
                }
            }
            Ok::<(), MailError>(())
        };
        let downloaded = timeout(FETCH_DEADLINE, downloading).await;
        if self.is_poisoned() {
            return Err(MailError::TooLarge);
        }
        downloaded??;
        self.drain_unsolicited();
        let raw = raw.ok_or(MailError::NotFound)?;
        if raw.len() > max_bytes {
            return Err(MailError::TooLarge);
        }
        Ok(raw)
    }

    /// Fetches multiple `BODY.PEEK[<section>]` parts for `uid` in a single `UID FETCH` round-trip.
    async fn fetch_parts_selected(
        &mut self,
        uid: u32,
        sections: &[(&str, usize)],
    ) -> Result<Vec<Option<Vec<u8>>>> {
        let mut results: Vec<Option<Vec<u8>>> = vec![None; sections.len()];
        if sections.is_empty() {
            return Ok(results);
        }
        let total_cap: u64 = sections
            .iter()
            .map(|&(_, cap)| cap as u64)
            .fold(MAX_FETCH_OVERHEAD_BYTES, u64::saturating_add);
        self.arm(total_cap);
        let items = sections
            .iter()
            .map(|&(sec, _)| format!("BODY.PEEK[{sec}]"))
            .collect::<Vec<_>>()
            .join(" ");
        let query = format!("(UID {items})");
        let downloading = async {
            let stream = timeout(
                COMMAND_TIMEOUT * 4,
                self.session.uid_fetch(uid.to_string(), &query),
            )
            .await?
            .map_err(MailError::from)?;
            futures::pin_mut!(stream);
            while let Some(fetch) = timeout(COMMAND_TIMEOUT * 4, stream.try_next())
                .await?
                .map_err(MailError::from)?
            {
                if fetch.uid == Some(uid) {
                    for (idx, &(sec, _)) in sections.iter().enumerate() {
                        if results[idx].is_none() {
                            if let Some(bytes) = extract_section_bytes(&fetch, sec) {
                                results[idx] = Some(bytes);
                            }
                        }
                    }
                }
            }
            Ok::<(), MailError>(())
        };
        let downloaded = timeout(FETCH_DEADLINE, downloading).await;
        if self.is_poisoned() {
            return Err(MailError::TooLarge);
        }
        downloaded??;
        self.drain_unsolicited();
        for (idx, &(_, max_bytes)) in sections.iter().enumerate() {
            if let Some(ref bytes) = results[idx] {
                if bytes.len() > max_bytes {
                    return Err(MailError::TooLarge);
                }
            }
        }
        Ok(results)
    }

    /// Fetches and decodes one MIME part (`BODY.PEEK[<part_id>]`) within `max_decoded_bytes`.
    pub async fn fetch_decoded_part(
        &mut self,
        folder: &str,
        uid: u32,
        part_id: &str,
        encoding: &TransferEncoding,
        max_decoded_bytes: usize,
    ) -> Result<Vec<u8>> {
        if max_decoded_bytes == 0 {
            return Err(MailError::InvalidInput);
        }
        let raw = self
            .fetch_part(folder, uid, part_id, wire_cap(encoding, max_decoded_bytes))
            .await?;
        let decoded = decode_transfer_bytes(&raw, encoding);
        if decoded.len() > max_decoded_bytes {
            return Err(MailError::TooLarge);
        }
        Ok(decoded)
    }

    /// Fetches one attachment on demand by 1-based `BODYSTRUCTURE` part index,
    /// returning `Ok(None)` when `BODYSTRUCTURE` is unavailable or the part is missing.
    pub async fn fetch_attachment(
        &mut self,
        folder: &str,
        uid: u32,
        part: u32,
    ) -> Result<Option<(AttachmentInfo, Vec<u8>)>> {
        if uid == 0 || part == 0 {
            return Err(MailError::InvalidInput);
        }
        let Some(structure) = self.fetch_body_structure(folder, uid).await? else {
            return Ok(None);
        };
        if structure.truncated {
            return Ok(None);
        }
        let Some(entry) = structure.parts.get((part as usize).saturating_sub(1)) else {
            return Ok(None);
        };
        if !matches!(entry.kind, PartKind::Attachment | PartKind::TextCalendar) {
            return Ok(None);
        }
        if entry.octets as usize > MAX_ATTACHMENT_BYTES.saturating_mul(2) {
            return Err(MailError::TooLarge);
        }
        let decoded = self
            .fetch_decoded_part(
                folder,
                uid,
                &entry.section,
                &entry.encoding,
                MAX_ATTACHMENT_BYTES,
            )
            .await?;
        let info = AttachmentInfo {
            part,
            filename: entry
                .filename
                .clone()
                .unwrap_or_else(|| format!("attachment-{part}")),
            content_type: entry.content_type.clone(),
            size: u32::try_from(decoded.len()).unwrap_or(u32::MAX),
            content_id: entry.content_id.clone(),
            inline: false,
            method: None,
        };
        Ok(Some((info, decoded)))
    }

    async fn try_fetch_message_parts(
        &mut self,
        folder: &str,
        uid: u32,
    ) -> Result<Option<MessageBody>> {
        let Some(structure) = self.fetch_body_structure(folder, uid).await? else {
            return Ok(None);
        };
        if structure.truncated || structure.parts.is_empty() {
            return Ok(None);
        }

        let text_cap = MAX_BODY_TEXT_BYTES.saturating_mul(2).max(4096);
        let mut sections: Vec<(&str, usize)> = vec![("HEADER", MAX_HEADER_BYTES)];
        let mut text_part_idx: Option<(usize, usize)> = None;
        let mut html_part_idx: Option<(usize, usize)> = None;
        let mut calendar_fetch_indices: Vec<(usize, usize, u32)> = Vec::new();
        let mut attachments = Vec::new();

        for (idx, part) in structure.parts.iter().enumerate() {
            let part_index = u32::try_from(idx + 1).unwrap_or(u32::MAX);
            match part.kind {
                PartKind::TextPlain if text_part_idx.is_none() => {
                    let slot = sections.len();
                    sections.push((&part.section, text_cap));
                    text_part_idx = Some((slot, idx));
                }
                PartKind::TextHtml if html_part_idx.is_none() => {
                    let slot = sections.len();
                    sections.push((&part.section, text_cap));
                    html_part_idx = Some((slot, idx));
                }
                PartKind::TextCalendar => {
                    let slot = sections.len();
                    sections.push((&part.section, MAX_INVITATION_BYTES));
                    calendar_fetch_indices.push((slot, idx, part_index));
                }
                PartKind::Attachment => {
                    attachments.push(AttachmentInfo {
                        part: part_index,
                        filename: part
                            .filename
                            .clone()
                            .unwrap_or_else(|| format!("attachment-{part_index}")),
                        content_type: part.content_type.clone(),
                        size: shown_attachment_size(&part.encoding, part.octets),
                        content_id: part.content_id.clone(),
                        inline: false,
                        method: None,
                    });
                }
                PartKind::TextPlain | PartKind::TextHtml | PartKind::Other => {}
            }
        }

        // The pictures the HTML shows by `cid:` come with the body (T-799):
        // without them the reader drew empty boxes and listed them as files.
        let mut inline_fetch: Vec<(usize, usize)> = Vec::new();
        if html_part_idx.is_some() {
            let mut budget = MAX_MESSAGE_BYTES;
            for (idx, part) in structure.parts.iter().enumerate() {
                if inline_fetch.len() >= MAX_ATTACHMENTS {
                    break;
                }
                let Some(cap) = inline_image_cap(part) else {
                    continue;
                };
                let Some(rest) = budget.checked_sub(cap) else {
                    break;
                };
                budget = rest;
                inline_fetch.push((sections.len(), idx));
                sections.push((&part.section, cap));
            }
        }

        if text_part_idx.is_none()
            && html_part_idx.is_none()
            && calendar_fetch_indices.is_empty()
            && attachments.is_empty()
        {
            return Ok(None);
        }

        let mut fetched = self.fetch_parts_selected(uid, &sections).await?;
        for (idx, &(section, cap)) in sections.iter().enumerate() {
            if fetched[idx].is_none() {
                if let Ok(bytes) = self.fetch_part_selected(uid, section, cap).await {
                    fetched[idx] = Some(bytes);
                }
            }
        }
        let header_bytes = fetched[0].as_deref().ok_or(MailError::NotFound)?;
        let mut header = mime::parse_list_header(header_bytes, None)?;
        header.uid = uid;

        let mut text = None;
        let mut html = None;
        let mut truncated = false;

        if let Some((slot, idx)) = text_part_idx {
            if let Some(raw) = fetched[slot].as_deref() {
                let (decoded, cut) =
                    decode_text_part(raw, &structure.parts[idx].encoding, MAX_BODY_TEXT_BYTES);
                text = Some(decoded);
                truncated |= cut;
            }
        }
        if let Some((slot, idx)) = html_part_idx {
            if let Some(raw) = fetched[slot].as_deref() {
                let (decoded, cut) =
                    decode_text_part(raw, &structure.parts[idx].encoding, MAX_BODY_TEXT_BYTES);
                html = Some(decoded);
                truncated |= cut;
            }
        }
        for (slot, idx, part_index) in calendar_fetch_indices {
            if let Some(raw) = fetched[slot].as_deref() {
                let part = &structure.parts[idx];
                let decoded = decode_transfer_bytes(raw, &part.encoding);
                attachments.push(AttachmentInfo {
                    part: part_index,
                    filename: part
                        .filename
                        .clone()
                        .unwrap_or_else(|| "invite.ics".to_string()),
                    content_type: part.content_type.clone(),
                    size: u32::try_from(decoded.len()).unwrap_or(u32::MAX),
                    content_id: part.content_id.clone(),
                    inline: false,
                    method: None,
                });
            }
        }

        let mut inline_images = Vec::new();
        for (slot, idx) in inline_fetch {
            let part = &structure.parts[idx];
            let Some(image) = fetched[slot]
                .as_deref()
                .and_then(|raw| inline_image_from(part, raw))
            else {
                continue;
            };
            let number = u32::try_from(idx + 1).unwrap_or(u32::MAX);
            if let Some(file) = attachments.iter_mut().find(|file| file.part == number) {
                file.inline = true;
            }
            inline_images.push(image);
        }

        if text.is_none() && html.is_none() && attachments.is_empty() {
            return Ok(None);
        }

        Ok(Some(MessageBody {
            header,
            reply_to: Vec::new(),
            text,
            html,
            truncated,
            attachments,
            inline_images,
            security: None,
        }))
    }

    /// Fetches and parses one message, fetching only text/calendar parts when
    /// `BODYSTRUCTURE` is available and falling back to full `fetch_raw`.
    pub async fn fetch_message(&mut self, folder: &str, uid: u32) -> Result<MessageBody> {
        if let Ok(Some(body)) = self.try_fetch_message_parts(folder, uid).await {
            return Ok(body);
        }
        let raw = self.fetch_raw(folder, uid).await?;
        let mut body = mime::parse_message(&raw)?;
        body.header.uid = uid;
        Ok(body)
    }

    async fn drain_stream<S, I>(stream: S) -> Result<()>
    where
        S: futures::Stream<Item = async_imap::error::Result<I>>,
    {
        futures::pin_mut!(stream);
        while timeout(COMMAND_TIMEOUT, stream.try_next())
            .await?
            .map_err(MailError::from)?
            .is_some()
        {}
        Ok(())
    }

    /// Sets or clears one flag on messages.
    pub async fn set_flag(
        &mut self,
        folder: &str,
        uids: &[u32],
        flag: FlagKind,
        on: bool,
    ) -> Result<()> {
        let set = uid_set(uids)?;
        self.select(folder, true).await?;
        self.arm(MAX_REPLY_BYTES);
        let sign = if on { '+' } else { '-' };
        let query = format!("{sign}FLAGS.SILENT ({})", flag.wire());
        let stream = timeout(COMMAND_TIMEOUT, self.session.uid_store(&set, &query))
            .await?
            .map_err(MailError::from)?;
        Self::drain_stream(stream).await?;
        self.drain_unsolicited();
        Ok(())
    }

    /// Copies messages to another folder.
    pub async fn copy_messages(&mut self, folder: &str, uids: &[u32], dest: &str) -> Result<()> {
        let set = uid_set(uids)?;
        let dest = wire_name(dest)?;
        self.select(folder, true).await?;
        self.arm(MAX_REPLY_BYTES);
        bounded(self.session.uid_copy(&set, &dest)).await?;
        self.drain_unsolicited();
        Ok(())
    }

    /// Moves messages: `UID MOVE` when offered, else copy then delete the
    /// originals by UID (which needs UIDPLUS so no other message is expunged).
    pub async fn move_messages(&mut self, folder: &str, uids: &[u32], dest: &str) -> Result<()> {
        let set = uid_set(uids)?;
        if folder == dest {
            return Err(MailError::InvalidInput);
        }
        if self.caps.move_ext {
            let dest = wire_name(dest)?;
            self.select(folder, true).await?;
            self.arm(MAX_REPLY_BYTES);
            bounded(self.session.uid_mv(&set, &dest)).await?;
            self.drain_unsolicited();
            return Ok(());
        }
        if !self.caps.uidplus {
            return Err(MailError::Unsupported);
        }
        self.copy_messages(folder, uids, dest).await?;
        self.expunge_uids(folder, uids).await
    }

    /// Permanently removes messages from a folder.
    pub async fn expunge_uids(&mut self, folder: &str, uids: &[u32]) -> Result<()> {
        let set = uid_set(uids)?;
        self.set_flag(folder, uids, FlagKind::Deleted, true).await?;
        if self.caps.uidplus {
            self.arm(MAX_REPLY_BYTES);
            let stream = timeout(COMMAND_TIMEOUT, self.session.uid_expunge(&set))
                .await?
                .map_err(MailError::from)?;
            Self::drain_stream(stream).await?;
            self.drain_unsolicited();
        }
        Ok(())
    }

    /// `UID SEARCH` over subject, sender and text; headers of the newest hits.
    pub async fn search(&mut self, folder: &str, query: &str) -> Result<Vec<MessageHeader>> {
        let command = search_command(query)?;
        self.select(folder, false).await?;
        let found = self.uid_search(&command).await?;
        let mut uids: Vec<u32> = found.into_iter().filter(|uid| *uid != 0).collect();
        uids.sort_unstable_by(|a, b| b.cmp(a));
        uids.truncate(MAX_SEARCH_HITS.min(MAX_PAGE as usize));
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        let mut rows = self.fetch_headers(LIST_FETCH_QUERY, &uids).await?;
        let wanted: HashSet<u32> = uids.into_iter().collect();
        rows.retain(|row| wanted.contains(&row.uid));
        Ok(rows)
    }

    /// Removes earlier copies of one draft (T-705): the messages in `folder`
    /// flagged `\Draft` whose Message-ID is `message_id`. A sent or received
    /// message with that id is never matched. At most
    /// [`MAX_DRAFT_COPIES`] copies go in one call; returns how many went.
    pub async fn delete_drafts_by_message_id(
        &mut self,
        folder: &str,
        message_id: &str,
    ) -> Result<u32> {
        if !draft_message_id_ok(message_id) {
            return Err(MailError::InvalidInput);
        }
        self.select(folder, true).await?;
        let mut uids = self
            .search_uids(&format!("DRAFT HEADER Message-ID \"<{message_id}>\""))
            .await?;
        if uids.is_empty() {
            return Ok(0);
        }
        uids.truncate(MAX_DRAFT_COPIES);
        self.expunge_uids(folder, &uids).await?;
        Ok(u32::try_from(uids.len()).unwrap_or(u32::MAX))
    }

    /// UIDs of the messages in `folder` with this Message-ID (T-711), at most
    /// a few: the same message can sit in a folder twice.
    pub async fn uids_by_message_id(&mut self, folder: &str, message_id: &str) -> Result<Vec<u32>> {
        if !crate::snooze::message_id_ok(message_id) {
            return Err(MailError::InvalidInput);
        }
        self.select(folder, true).await?;
        let mut uids = self
            .search_uids(&format!("HEADER Message-ID \"<{message_id}>\""))
            .await?;
        uids.truncate(MAX_DRAFT_COPIES);
        Ok(uids)
    }

    /// Appends a message to a folder with the given flags.
    pub async fn append(&mut self, folder: &str, flags: &[&str], raw: &[u8]) -> Result<()> {
        let wire = wire_name(folder)?;
        if raw.len() > MAX_MESSAGE_BYTES {
            return Err(MailError::TooLarge);
        }
        let flags = if flags.is_empty() {
            None
        } else if flags.iter().all(|flag| {
            flag.starts_with('\\') && flag[1..].bytes().all(|b| b.is_ascii_alphabetic())
        }) {
            Some(format!("({})", flags.join(" ")))
        } else {
            return Err(MailError::InvalidInput);
        };
        self.arm(MAX_REPLY_BYTES);
        bounded(self.session.append(&wire, flags.as_deref(), None, raw)).await?;
        self.drain_unsolicited();
        Ok(())
    }

    /// Creates a folder. `path` is its full name, levels joined by the
    /// account's delimiter; a `NO` comes back as [`MailError::ServerRejected`].
    pub async fn create_folder(&mut self, path: &str) -> Result<()> {
        let wire = wire_name(path)?;
        self.arm(MAX_REPLY_BYTES);
        let result = bounded(self.session.create(&wire)).await;
        self.drain_unsolicited();
        result
    }

    /// Renames or moves a folder; the server moves everything below it too.
    /// A `NO` comes back as [`MailError::ServerRejected`].
    pub async fn rename_folder(&mut self, from: &str, to: &str) -> Result<()> {
        let from = wire_name(from)?;
        let to = wire_name(to)?;
        // The selected folder may be the one that moves.
        self.selected = None;
        self.arm(MAX_REPLY_BYTES);
        let result = bounded(self.session.rename(&from, &to)).await;
        self.drain_unsolicited();
        result
    }

    /// Deletes one folder and its messages. A `NO` comes back as
    /// [`MailError::ServerRejected`].
    pub async fn delete_folder(&mut self, path: &str) -> Result<()> {
        let wire = wire_name(path)?;
        // The selected folder may be the one that goes.
        self.selected = None;
        self.arm(MAX_REPLY_BYTES);
        let result = bounded(self.session.delete(&wire)).await;
        self.drain_unsolicited();
        result
    }

    /// `UID SEARCH <criteria>` in the selected folder: the UIDs the server
    /// listed. The reply is read here rather than through async-imap's
    /// `uid_search`, which stops at the tagged reply without looking at its
    /// status, so a server `NO` came back as an empty result (T-525). A `NO`
    /// is [`MailError::ServerRejected`], a `BAD` [`MailError::Protocol`].
    async fn uid_search(&mut self, criteria: &str) -> Result<HashSet<u32>> {
        self.arm(MAX_SEARCH_REPLY_BYTES);
        let command = format!("UID SEARCH {criteria}");
        let session = &mut self.session;
        let result: std::result::Result<async_imap::error::Result<HashSet<u32>>, _> =
            timeout(COMMAND_TIMEOUT, async {
                let tag = session.run_command(&command).await?;
                let mut found = HashSet::new();
                loop {
                    let Some(response) = session
                        .read_response()
                        .await
                        .map_err(async_imap::error::Error::Io)?
                    else {
                        return Err(async_imap::error::Error::ConnectionLost);
                    };
                    match response.parsed() {
                        Response::MailboxData(MailboxDatum::Search(uids)) => {
                            found.extend(uids.iter().copied());
                        }
                        Response::Done {
                            tag: done, status, ..
                        } if *done == tag => {
                            return match status {
                                Status::Ok => Ok(found),
                                Status::No => Err(async_imap::error::Error::No(String::new())),
                                _ => Err(async_imap::error::Error::Bad(String::new())),
                            };
                        }
                        // Unsolicited news (EXISTS, EXPUNGE, FETCH flags) is
                        // dropped, as `drain_unsolicited` does after every command.
                        _ => {}
                    }
                }
            })
            .await;
        self.drain_unsolicited();
        Ok(result??)
    }

    /// The UIDs `UID SEARCH <criteria>` finds in the selected folder, sorted.
    async fn search_uids(&mut self, criteria: &str) -> Result<Vec<u32>> {
        let found = self.uid_search(criteria).await?;
        let mut uids: Vec<u32> = found.into_iter().filter(|uid| *uid != 0).collect();
        uids.sort_unstable();
        Ok(uids)
    }

    /// `UID STORE` of `query` on `uids` in the selected folder, in chunks.
    async fn store_chunked(&mut self, uids: &[u32], query: &str) -> Result<()> {
        for chunk in uids.chunks(STORE_CHUNK) {
            let set = uid_set(chunk)?;
            self.arm(MAX_REPLY_BYTES);
            let stream = timeout(COMMAND_TIMEOUT, self.session.uid_store(&set, query))
                .await?
                .map_err(MailError::from)?;
            Self::drain_stream(stream).await?;
            self.drain_unsolicited();
        }
        Ok(())
    }

    /// `UID SEARCH` that must find something: a refused search is already an
    /// error, and when `STATUS` said the folder holds matching messages an
    /// empty answer is still taken as the server's refusal, so a server whose
    /// two answers disagree changes nothing.
    async fn search_expected(&mut self, criteria: &str, expected: u32) -> Result<Vec<u32>> {
        let uids = self.search_uids(criteria).await?;
        if uids.is_empty() && expected > 0 {
            return Err(MailError::ServerRejected);
        }
        Ok(uids)
    }

    /// Marks every unread message of a folder read; returns how many changed.
    pub async fn mark_all_seen(&mut self, folder: &str) -> Result<u32> {
        let unseen = self.status_count(folder, "UNSEEN").await?;
        if unseen == 0 {
            return Ok(0);
        }
        self.select(folder, true).await?;
        let uids = self.search_expected("UNSEEN", unseen).await?;
        self.store_chunked(&uids, "+FLAGS.SILENT (\\Seen)").await?;
        Ok(u32::try_from(uids.len()).unwrap_or(u32::MAX))
    }

    /// Removes every message of a folder for good; returns how many went.
    /// Uses `UID EXPUNGE` per chunk with UIDPLUS, else one `EXPUNGE` (every
    /// message of the folder is flagged, so nothing else is removed).
    pub async fn empty_folder(&mut self, folder: &str) -> Result<u32> {
        let held = self.message_count(folder).await?;
        if held == 0 {
            return Ok(0);
        }
        self.select(folder, true).await?;
        let uids = self.search_expected("ALL", held).await?;
        self.store_chunked(&uids, "+FLAGS.SILENT (\\Deleted)")
            .await?;
        if self.caps.uidplus {
            for chunk in uids.chunks(STORE_CHUNK) {
                let set = uid_set(chunk)?;
                self.arm(MAX_REPLY_BYTES);
                let stream = timeout(COMMAND_TIMEOUT, self.session.uid_expunge(&set))
                    .await?
                    .map_err(MailError::from)?;
                Self::drain_stream(stream).await?;
                self.drain_unsolicited();
            }
        } else if !uids.is_empty() {
            self.arm(MAX_REPLY_BYTES);
            let stream = timeout(COMMAND_TIMEOUT, self.session.expunge())
                .await?
                .map_err(MailError::from)?;
            Self::drain_stream(stream).await?;
            self.drain_unsolicited();
        }
        Ok(u32::try_from(uids.len()).unwrap_or(u32::MAX))
    }

    /// How many messages a folder holds (`STATUS (MESSAGES)`).
    pub async fn message_count(&mut self, path: &str) -> Result<u32> {
        self.status_count(path, "MESSAGES").await
    }

    /// One `STATUS` figure of a folder: `MESSAGES` or `UNSEEN`.
    async fn status_count(&mut self, path: &str, item: &str) -> Result<u32> {
        let wire = wire_name(path)?;
        self.arm(MAX_REPLY_BYTES);
        let result = bounded(self.session.status(&wire, &format!("({item})"))).await;
        self.drain_unsolicited();
        // As for SELECT: a refused STATUS names a folder that is not there.
        let status = result.map_err(|error| match error {
            MailError::ServerRejected => MailError::NotFound,
            other => other,
        })?;
        Ok(if item == "UNSEEN" {
            status.unseen.unwrap_or(0)
        } else {
            status.exists
        })
    }

    /// Waits on IDLE in `folder` until the server reports a change, the renewal
    /// interval passes, or `stop` is notified. Returns the session for reuse.
    pub async fn watch(mut self, folder: &str, stop: &Notify) -> Result<(Self, WatchOutcome)> {
        if !self.caps.idle {
            return Err(MailError::Unsupported);
        }
        self.select(folder, false).await?;
        self.arm(MAX_REPLY_BYTES);
        let mut idle = self.session.idle();
        timeout(COMMAND_TIMEOUT, idle.init())
            .await?
            .map_err(MailError::from)?;
        let outcome = {
            let (wait, _interrupt) = idle.wait_with_timeout(IDLE_RENEW);
            tokio::select! {
                response = wait => match response.map_err(MailError::from)? {
                    async_imap::extensions::idle::IdleResponse::NewData(_) => WatchOutcome::Changed,
                    _ => WatchOutcome::Idle,
                },
                () = stop.notified() => WatchOutcome::Stopped,
            }
        };
        let session = timeout(COMMAND_TIMEOUT, idle.done())
            .await?
            .map_err(MailError::from)?;
        self.session = session;
        self.drain_unsolicited();
        Ok((self, outcome))
    }
}

fn extract_section_bytes(fetch: &async_imap::types::Fetch, section: &str) -> Option<Vec<u8>> {
    if section == "HEADER" {
        return fetch.header().map(<[u8]>::to_vec);
    }
    let nums: std::result::Result<Vec<u32>, _> =
        section.split('.').map(str::parse::<u32>).collect();
    let path = SectionPath::Part(nums.ok()?, None);
    fetch.section(&path).map(<[u8]>::to_vec)
}

fn is_valid_section(section: &str) -> bool {
    section == "HEADER"
        || (!section.is_empty()
            && section.len() <= 64
            && section
                .split('.')
                .all(|seg| !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit())))
}

/// Bytes on the wire that hold at most `max_decoded_bytes` once decoded.
fn wire_cap(encoding: &TransferEncoding, max_decoded_bytes: usize) -> usize {
    match encoding {
        TransferEncoding::Base64 => max_decoded_bytes
            .saturating_mul(4)
            .saturating_div(3)
            .saturating_add(4096),
        TransferEncoding::QuotedPrintable => {
            max_decoded_bytes.saturating_mul(3).saturating_add(4096)
        }
        _ => max_decoded_bytes.saturating_add(4096),
    }
}

/// The attachment size the list shows: the decoded size, estimated from the
/// encoded octets the server reports for the part. Base64 is written in
/// 76-character lines with CRLF (78 octets carry 57 decoded bytes), so the
/// estimate is `octets * 57 / 78`. Other encodings keep the reported octets.
/// Limits keep using the encoded octets (see [`wire_cap`]).
fn shown_attachment_size(encoding: &TransferEncoding, octets: u32) -> u32 {
    match encoding {
        TransferEncoding::Base64 => {
            let decoded = u64::from(octets) * 57 / 78;
            u32::try_from(decoded).unwrap_or(u32::MAX)
        }
        _ => octets,
    }
}

/// A Content-ID without its angle brackets; `None` when nothing is left.
fn bare_content_id(raw: &str) -> Option<String> {
    let id = raw
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim();
    (!id.is_empty()).then(|| id.to_owned())
}

/// The fetch cap of a part the HTML may show by `cid:` (T-799): a picture
/// type with a Content-ID, small enough to keep once decoded. `None` for any
/// other part, so text, calendar and ordinary files are never fetched here.
fn inline_image_cap(part: &BodyPart) -> Option<usize> {
    if !matches!(part.kind, PartKind::Attachment | PartKind::Other)
        || !mime::is_safe_inline_image(&part.content_type)
    {
        return None;
    }
    bare_content_id(part.content_id.as_deref()?)?;
    let cap = wire_cap(&part.encoding, MAX_INLINE_BYTES);
    (usize::try_from(part.octets).ok()? <= cap).then_some(cap)
}

/// The decoded picture of an inline part; `None` when it is empty or larger
/// than [`MAX_INLINE_BYTES`] once decoded.
fn inline_image_from(part: &BodyPart, raw: &[u8]) -> Option<InlineImage> {
    let content_id = bare_content_id(part.content_id.as_deref()?)?;
    let data = decode_transfer_bytes(raw, &part.encoding);
    if data.is_empty() || data.len() > MAX_INLINE_BYTES {
        return None;
    }
    Some(InlineImage {
        content_id,
        content_type: part.content_type.clone(),
        data,
    })
}

fn decode_transfer_bytes(raw: &[u8], encoding: &TransferEncoding) -> Vec<u8> {
    match encoding {
        TransferEncoding::Base64 => {
            let filtered: Vec<u8> = raw
                .iter()
                .copied()
                .filter(|b| !b.is_ascii_whitespace())
                .collect();
            base64::engine::general_purpose::STANDARD
                .decode(&filtered)
                .unwrap_or_else(|_| raw.to_vec())
        }
        TransferEncoding::QuotedPrintable => decode_quoted_printable(raw),
        TransferEncoding::SevenBit
        | TransferEncoding::EightBit
        | TransferEncoding::Binary
        | TransferEncoding::Other(_) => raw.to_vec(),
    }
}

fn decode_text_part(raw: &[u8], encoding: &TransferEncoding, max_bytes: usize) -> (String, bool) {
    let decoded = decode_transfer_bytes(raw, encoding);
    let truncated = decoded.len() > max_bytes;
    let slice = if truncated {
        &decoded[..max_bytes]
    } else {
        &decoded[..]
    };
    (String::from_utf8_lossy(slice).into_owned(), truncated)
}

fn decode_quoted_printable(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'=' {
            if i + 2 < input.len() && input[i + 1] == b'\r' && input[i + 2] == b'\n' {
                i += 3;
                continue;
            }
            if i + 1 < input.len() && input[i + 1] == b'\n' {
                i += 2;
                continue;
            }
            if i + 2 < input.len() {
                if let (Some(hi), Some(lo)) = (hex_val(input[i + 1]), hex_val(input[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(input[i]);
        i += 1;
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// The most copies of one draft [`ImapSession::delete_drafts_by_message_id`] removes.
pub const MAX_DRAFT_COPIES: usize = 16;

/// A Message-ID Zephium wrote for a draft (ULID `@` domain): only the
/// characters that need no quoting inside an IMAP quoted string.
pub fn draft_message_id_ok(id: &str) -> bool {
    (3..=255).contains(&id.len())
        && id.contains('@')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+' | b'@'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_page_fetches_only_the_list_fields() {
        assert!(
            LIST_FETCH_QUERY.contains(&format!("BODY.PEEK[HEADER.FIELDS ({LIST_HEADER_FIELDS})]"))
        );
        assert!(!LIST_FETCH_QUERY.contains("BODY.PEEK[HEADER]"));
        assert!(LIST_FETCH_QUERY.contains("BODY.PEEK[TEXT]<0.1024>"));
        for field in [
            "FROM",
            "SUBJECT",
            "DATE",
            "CONTENT-TYPE",
            "CONTENT-TRANSFER-ENCODING",
        ] {
            assert!(LIST_HEADER_FIELDS.split(' ').any(|f| f == field), "{field}");
        }
    }

    #[test]
    fn uid_sets_are_bounded_and_numeric() {
        assert_eq!(uid_set(&[3, 7]).unwrap(), "3,7");
        assert_eq!(uid_set(&[]), Err(MailError::InvalidInput));
        assert_eq!(uid_set(&[0]), Err(MailError::InvalidInput));
        assert_eq!(
            uid_set(&vec![1; MAX_UIDS_PER_COMMAND + 1]),
            Err(MailError::InvalidInput)
        );
    }

    #[test]
    fn a_page_is_the_newest_real_uids_with_a_cursor_while_older_ones_may_remain() {
        // Sparse UIDs (T-972): five messages across a wide window fill a page.
        let sparse = [1, 1_000, 2_000, 3_000, 4_000];
        assert_eq!(
            plan_page(&sparse, 3, 1),
            (vec![2_000, 3_000, 4_000], Some(2_000))
        );
        // The window reached UID 1 and everything found fits: the end.
        assert_eq!(plan_page(&sparse, 5, 1), (sparse.to_vec(), None));
        assert_eq!(plan_page(&sparse, 200, 1), (sparse.to_vec(), None));
        // A full page from a window that stops above UID 1 may have older mail.
        assert_eq!(
            plan_page(&[951, 960, 970], 3, 951),
            (vec![951, 960, 970], Some(951))
        );
        // A short page from such a window keeps paging from its oldest UID.
        assert_eq!(plan_page(&[960, 970], 3, 951), (vec![960, 970], Some(960)));
        // Nothing found: done at UID 1, otherwise continue below the window.
        assert_eq!(plan_page(&[], 50, 1), (Vec::new(), None));
        assert_eq!(plan_page(&[], 50, 777), (Vec::new(), Some(777)));
        // A dense folder behaves as the fixed window did.
        let dense: Vec<u32> = (951..=1_000).collect();
        let (page, next) = plan_page(&dense, 50, 951);
        assert_eq!(page, dense);
        assert_eq!(next, Some(951));
        // The page never exceeds the limit and is always fetchable.
        let many: Vec<u32> = (1..=450).collect();
        let (page, next) = plan_page(&many, MAX_PAGE, 1);
        assert_eq!(page.len(), MAX_PAGE as usize);
        assert_eq!(page.last(), Some(&450));
        assert_eq!(next, Some(251));
        assert!(uid_set(&page).is_ok());
    }

    struct LoopbackConnector;
    impl Connector for LoopbackConnector {
        fn connect<'a>(
            &'a self,
            endpoint: &'a Endpoint,
        ) -> crate::BoxFuture<'a, Result<BoxStream>> {
            Box::pin(async move {
                let stream =
                    tokio::net::TcpStream::connect((endpoint.host.as_str(), endpoint.port))
                        .await
                        .map_err(|_| MailError::Offline)?;
                Ok(Box::new(stream) as BoxStream)
            })
        }
    }

    /// A one-connection fake IMAP server whose folder holds `uids`. It answers
    /// `UID SEARCH UID a:b` with the UIDs in that range (or `NO` when
    /// `reject_search`) and `UID FETCH` with one header row per named UID, and
    /// logs every command it sees.
    async fn serve_folder(
        uids: Vec<u32>,
        reject_search: bool,
    ) -> (
        u16,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        tokio::task::JoinHandle<()>,
    ) {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let commands_log = Arc::clone(&log);
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read_half, mut write_half) = stream.into_split();
            let mut reader = BufReader::new(read_half);
            write_half
                .write_all(b"* OK [CAPABILITY IMAP4rev1 AUTH=PLAIN] Ready\r\n")
                .await
                .unwrap();
            let uid_next = uids.iter().max().map_or(1, |max| max + 1);
            let mut line = String::new();
            while reader.read_line(&mut line).await.unwrap() > 0 {
                let trimmed = line.trim().to_string();
                commands_log.lock().unwrap().push(trimmed.clone());
                let tag = trimmed
                    .split_whitespace()
                    .next()
                    .unwrap_or("A0")
                    .to_string();
                let upper = trimmed.to_ascii_uppercase();
                let answer: Vec<u8> = if upper.contains(" CAPABILITY") {
                    format!("* CAPABILITY IMAP4rev1 AUTH=PLAIN\r\n{tag} OK Capability\r\n")
                        .into_bytes()
                } else if upper.contains(" LOGIN ") {
                    format!("{tag} OK Logged in\r\n").into_bytes()
                } else if upper.contains(" SELECT ") || upper.contains(" EXAMINE ") {
                    format!(
                        "* {} EXISTS\r\n* FLAGS (\\Seen)\r\n* OK [UIDVALIDITY 1] UIDs valid\r\n\
                         * OK [UIDNEXT {uid_next}] Predicted\r\n{tag} OK [READ-ONLY] Selected\r\n",
                        uids.len()
                    )
                    .into_bytes()
                } else if upper.contains(" UID SEARCH UID ") {
                    if reject_search {
                        format!("{tag} NO Search refused\r\n").into_bytes()
                    } else {
                        let range = upper.rsplit("UID ").next().unwrap_or("").to_string();
                        let (low, high) = range.split_once(':').unwrap();
                        let (low, high): (u32, u32) = (low.parse().unwrap(), high.parse().unwrap());
                        let hits: Vec<String> = uids
                            .iter()
                            .filter(|uid| (low..=high).contains(uid))
                            .map(u32::to_string)
                            .collect();
                        if hits.is_empty() {
                            format!("* SEARCH\r\n{tag} OK Search done\r\n").into_bytes()
                        } else {
                            format!("* SEARCH {}\r\n{tag} OK Search done\r\n", hits.join(" "))
                                .into_bytes()
                        }
                    }
                } else if upper.contains(" UID FETCH ") {
                    let set = trimmed.split_whitespace().nth(3).unwrap_or("");
                    let mut out = Vec::new();
                    for (index, uid) in set
                        .split(',')
                        .filter_map(|u| u.parse::<u32>().ok())
                        .enumerate()
                    {
                        if !upper.contains("HEADER.FIELDS") {
                            out.extend_from_slice(
                                format!("* {} FETCH (UID {uid} FLAGS (\\Flagged))\r\n", index + 1)
                                    .as_bytes(),
                            );
                            continue;
                        }
                        let header = format!("From: a@example.com\r\nSubject: Mail {uid}\r\n\r\n");
                        out.extend_from_slice(
                            format!(
                                "* {} FETCH (UID {uid} FLAGS (\\Seen) RFC822.SIZE 10 BODY[HEADER.FIELDS (FROM SUBJECT)] {{{}}}\r\n",
                                index + 1,
                                header.len()
                            )
                            .as_bytes(),
                        );
                        out.extend_from_slice(header.as_bytes());
                        if upper.contains("BODY.PEEK[TEXT]") {
                            let text = format!("Text {uid}");
                            out.extend_from_slice(
                                format!(" BODY[TEXT]<0> {{{}}}\r\n{text}", text.len()).as_bytes(),
                            );
                        }
                        out.extend_from_slice(b")\r\n");
                    }
                    out.extend_from_slice(format!("{tag} OK Fetch done\r\n").as_bytes());
                    out
                } else if upper.contains(" LOGOUT") {
                    write_half
                        .write_all(format!("* BYE\r\n{tag} OK Logout\r\n").as_bytes())
                        .await
                        .unwrap();
                    break;
                } else {
                    format!("{tag} BAD Unexpected\r\n").into_bytes()
                };
                write_half.write_all(&answer).await.unwrap();
                line.clear();
            }
        });
        (port, log, server)
    }

    async fn connect_to(port: u16) -> ImapSession {
        let endpoint = Endpoint {
            host: "127.0.0.1".to_string(),
            port,
            security: Security::Tls,
        };
        ImapSession::connect(
            &LoopbackConnector,
            &endpoint,
            "alice",
            &Credential::Password(zeroize::Zeroizing::new("secret".to_string())),
        )
        .await
        .unwrap()
    }

    fn uids_of(page: &HeaderPage) -> Vec<u32> {
        page.messages.iter().map(|message| message.uid).collect()
    }

    #[tokio::test]
    async fn headers_page_a_sparse_folder_by_real_uids() {
        // Outlook-like: thousands between neighbours, 25 messages in all.
        let uids: Vec<u32> = std::iter::once(1)
            .chain((1..25).map(|n| n * 1_000))
            .collect();
        let (port, log, server) = serve_folder(uids.clone(), false).await;
        let mut session = connect_to(port).await;

        let first = session.headers("INBOX", None, 10).await.unwrap();
        assert_eq!(first.total, 25);
        let expected: Vec<u32> = (15..25).rev().map(|n| n * 1_000).collect();
        assert_eq!(uids_of(&first), expected);
        assert_eq!(first.next_before, Some(15_000));

        let second = session
            .headers("INBOX", first.next_before, 10)
            .await
            .unwrap();
        let expected: Vec<u32> = (5..15).rev().map(|n| n * 1_000).collect();
        assert_eq!(uids_of(&second), expected);
        assert_eq!(second.next_before, Some(5_000));

        // The last page is short and ends the folder.
        let third = session
            .headers("INBOX", second.next_before, 10)
            .await
            .unwrap();
        let mut expected: Vec<u32> = (1..5).rev().map(|n| n * 1_000).collect();
        expected.push(1);
        assert_eq!(uids_of(&third), expected);
        assert_eq!(third.next_before, None);

        session.logout().await;
        server.await.unwrap();
        // Only the real UIDs are fetched, never a UID range.
        let log = log.lock().unwrap();
        let sets: Vec<&str> = log
            .iter()
            .filter(|c| c.contains(" UID FETCH "))
            .filter_map(|c| c.split_whitespace().nth(3))
            .collect();
        assert_eq!(sets.len(), 3);
        assert!(sets.iter().all(|set| !set.contains(':')));
    }

    #[tokio::test]
    async fn headers_page_a_dense_folder_with_one_search() {
        let uids: Vec<u32> = (1..=120).collect();
        let (port, log, server) = serve_folder(uids, false).await;
        let mut session = connect_to(port).await;

        let first = session.headers("INBOX", None, 50).await.unwrap();
        assert_eq!(uids_of(&first), (71..=120).rev().collect::<Vec<u32>>());
        assert_eq!(first.next_before, Some(71));
        let second = session
            .headers("INBOX", first.next_before, 50)
            .await
            .unwrap();
        assert_eq!(uids_of(&second), (21..=70).rev().collect::<Vec<u32>>());
        assert_eq!(second.next_before, Some(21));
        let last = session
            .headers("INBOX", second.next_before, 50)
            .await
            .unwrap();
        assert_eq!(uids_of(&last), (1..=20).rev().collect::<Vec<u32>>());
        assert_eq!(last.next_before, None);

        session.logout().await;
        server.await.unwrap();
        // A dense folder needs one search per page: no widening.
        let searches = log
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.to_ascii_uppercase().contains("UID SEARCH"))
            .count();
        assert_eq!(searches, 3);
    }

    /// The `UID FETCH` commands of a log, without their tags.
    fn fetches(log: &std::sync::Mutex<Vec<String>>) -> Vec<String> {
        log.lock()
            .unwrap()
            .iter()
            .filter_map(|c| c.split_once(" UID FETCH ").map(|(_, rest)| rest.to_owned()))
            .collect()
    }

    #[test]
    fn rows_without_previews_ask_for_the_same_fields_and_no_body() {
        assert_eq!(
            LIST_FETCH_QUERY.replace(" BODY.PEEK[TEXT]<0.1024>", ""),
            LIST_ROWS_QUERY
        );
    }

    #[tokio::test]
    async fn a_known_page_reads_only_flags_and_a_new_message_only_its_own_row() {
        let (port, log, server) = serve_folder((1..=5).collect(), false).await;
        let mut session = connect_to(port).await;
        let known = |uids: std::ops::RangeInclusive<u32>, uid_validity: u32| FolderRows {
            uid_validity,
            rows: uids
                .map(|uid| {
                    let header = MessageHeader {
                        uid,
                        snippet: format!("Known {uid}"),
                        ..MessageHeader::default()
                    };
                    (
                        uid,
                        KnownRow {
                            header,
                            previewed: uid != 2,
                        },
                    )
                })
                .collect(),
        };

        let rows = known(1..=4, 1);
        let read = session
            .list_page("INBOX", None, 50, Some(&rows), false)
            .await
            .unwrap();
        assert_eq!(uids_of(&read.page), [5, 4, 3, 2, 1]);
        assert_eq!(read.bare, [5, 2]);
        assert_eq!(read.page.messages[0].subject, "Mail 5");
        assert_eq!(read.page.messages[1].snippet, "Known 4");
        // The flags are the server's, not the remembered ones.
        assert!(read.page.messages[1].flags.flagged);
        let timings = session.last_timings();
        assert_eq!((timings.new_rows, timings.known_rows), (1, 4));
        assert!(timings.bytes > 0);

        // With previews, the row that lacks one is read again.
        let read = session
            .list_page("INBOX", Some(5), 50, Some(&rows), true)
            .await
            .unwrap();
        assert!(read.bare.is_empty());
        assert_eq!(read.page.messages[2].snippet, "Text 2");

        // Rows of another UIDVALIDITY are not used.
        let stale = known(1..=5, 9);
        let read = session
            .list_page("INBOX", None, 50, Some(&stale), false)
            .await
            .unwrap();
        assert_eq!(read.bare, [5, 4, 3, 2, 1]);
        assert_eq!(
            session.preview_rows("INBOX", 9, &[1]).await.err(),
            Some(MailError::NotFound)
        );

        session.logout().await;
        server.await.unwrap();
        assert_eq!(
            fetches(&log),
            [
                format!("5 {LIST_ROWS_QUERY}"),
                format!("1,2,3,4 {LIST_FLAGS_QUERY}"),
                format!("2 {LIST_FETCH_QUERY}"),
                format!("1,3,4 {LIST_FLAGS_QUERY}"),
                format!("1,2,3,4,5 {LIST_ROWS_QUERY}"),
            ]
        );
    }

    struct NoSmtp;

    impl crate::smtp::SmtpSender for NoSmtp {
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
            _raw: &'a crate::smtp::Composed,
        ) -> futures::future::BoxFuture<'a, Result<()>> {
            Box::pin(async { Ok(()) })
        }
    }

    #[tokio::test]
    async fn the_engine_lists_rows_first_fills_previews_in_turns_and_remembers_them() {
        use crate::vault::PasswordVault as _;
        let (port, log, server) = serve_folder((1..=12).collect(), false).await;
        let endpoint = Endpoint {
            host: "127.0.0.1".into(),
            port,
            security: Security::Tls,
        };
        let account = crate::model::Account {
            id: "acc-1".into(),
            display_name: "Me".into(),
            email: "me@example.com".into(),
            imap: endpoint.clone(),
            smtp: endpoint,
            username: "me@example.com".into(),
            colour: "#3366cc".into(),
            signature: String::new(),
            save_sent_copy: true,
            auth: crate::auth::AuthKind::Password,
        };
        let vault = Arc::new(crate::vault::MemoryVault::default());
        vault.set("acc-1", "secret").unwrap();
        let engine =
            crate::engine::MailEngine::new(Arc::new(LoopbackConnector), vault, Arc::new(NoSmtp));

        let (first, _) = engine.list_page(&account, "INBOX", None, 50).await.unwrap();
        assert_eq!(first.bare.len(), 12);
        assert!(first.page.messages.iter().all(|row| row.snippet.is_empty()));

        // Not admitted: nothing is asked.
        let stopped = engine
            .fill_previews(&account, "INBOX", 1, &first.bare, || false)
            .await;
        assert_eq!((stopped.rows, stopped.failed), (0, None));

        let filled = engine
            .fill_previews(&account, "INBOX", 1, &first.bare, || true)
            .await;
        assert_eq!(
            (filled.rows, filled.with_text, filled.failed),
            (12, 12, None)
        );

        let (again, timings) = engine.list_page(&account, "INBOX", None, 50).await.unwrap();
        assert!(again.bare.is_empty());
        assert_eq!(again.page.messages[0].snippet, "Text 12");
        assert_eq!((timings.new_rows, timings.known_rows), (0, 12));
        assert_eq!(engine.known_snippets("acc-1", "INBOX")[&7], "Text 7");

        engine.forget("acc-1").await;
        assert!(engine.known_snippets("acc-1", "INBOX").is_empty());
        server.await.unwrap();
        assert_eq!(
            fetches(&log),
            [
                format!("1,2,3,4,5,6,7,8,9,10,11,12 {LIST_ROWS_QUERY}"),
                format!("12,11,10,9,8,7,6,5,4,3 {LIST_FETCH_QUERY}"),
                format!("2,1 {LIST_FETCH_QUERY}"),
                format!("1,2,3,4,5,6,7,8,9,10,11,12 {LIST_FLAGS_QUERY}"),
            ]
        );
    }

    #[tokio::test]
    async fn headers_of_an_empty_folder_end_without_a_search() {
        let (port, log, server) = serve_folder(Vec::new(), false).await;
        let mut session = connect_to(port).await;
        let page = session.headers("INBOX", None, 50).await.unwrap();
        assert!(page.messages.is_empty());
        assert_eq!(page.next_before, None);
        session.logout().await;
        server.await.unwrap();
        assert!(!log
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.to_ascii_uppercase().contains("UID SEARCH")));
    }

    #[tokio::test]
    async fn a_refused_search_is_an_error_not_an_empty_page() {
        let (port, _log, server) = serve_folder(vec![5, 9, 30], true).await;
        let mut session = connect_to(port).await;
        let result = session.headers("INBOX", None, 50).await;
        assert_eq!(result.err(), Some(MailError::ServerRejected));
        session.logout().await;
        server.await.unwrap();
    }

    #[test]
    fn search_quotes_and_rejects_injection() {
        assert_eq!(
            search_command("hello").unwrap(),
            "OR SUBJECT \"hello\" OR FROM \"hello\" TEXT \"hello\""
        );
        assert!(search_command("grüße")
            .unwrap()
            .starts_with("CHARSET UTF-8 "));
        // A double quote groups words now (T-700); a backslash is still escaped.
        assert_eq!(
            search_command("a\\c").unwrap(),
            "OR SUBJECT \"a\\\\c\" OR FROM \"a\\\\c\" TEXT \"a\\\\c\""
        );
        assert_eq!(
            search_command(
                "bill from:ann to:\"Bob S\" subject:Q3 has:attachment before:2024-03-01 after:2024-01-15"
            )
            .unwrap(),
            concat!(
                "OR SUBJECT \"bill\" OR FROM \"bill\" TEXT \"bill\" FROM \"ann\" ",
                "OR TO \"Bob S\" CC \"Bob S\" SUBJECT \"Q3\" ",
                "HEADER Content-Type \"multipart/mixed\" BEFORE 1-Mar-2024 SINCE 15-Jan-2024"
            )
        );
        assert_eq!(
            search_command("has:attachment").unwrap(),
            "HEADER Content-Type \"multipart/mixed\""
        );
        assert_eq!(
            search_command("body:\"quarterly plan\"").unwrap(),
            "BODY \"quarterly plan\""
        );
        for bad in ["", "   ", "x\r\nA1 DELETE", "x\0"] {
            assert_eq!(search_command(bad), Err(MailError::InvalidInput), "{bad:?}");
        }
        assert_eq!(
            search_command(&"a".repeat(MAX_QUERY_BYTES + 1)),
            Err(MailError::InvalidInput)
        );
    }

    #[test]
    fn roles_come_from_names_when_special_use_is_missing() {
        assert_eq!(role_from_name("INBOX"), FolderRole::Inbox);
        assert_eq!(role_from_name("INBOX.Sent Items"), FolderRole::Sent);
        assert_eq!(role_from_name("Entwürfe"), FolderRole::Drafts);
        assert_eq!(role_from_name("Papierkorb"), FolderRole::Trash);
        assert_eq!(role_from_name("Projects/Alpha"), FolderRole::Other);
        // The app's other locales, with a namespace prefix or a different delimiter.
        for (name, role) in [
            ("Papelera", FolderRole::Trash),
            ("INBOX.Corbeille", FolderRole::Trash),
            ("Cestino", FolderRole::Trash),
            ("ごみ箱", FolderRole::Trash),
            ("휴지통", FolderRole::Trash),
            ("Lixeira", FolderRole::Trash),
            ("Корзина", FolderRole::Trash),
            ("Çöp Kutusu", FolderRole::Trash),
            ("Кошик", FolderRole::Trash),
            ("已删除邮件", FolderRole::Trash),
            ("垃圾桶", FolderRole::Trash),
            ("Éléments envoyés", FolderRole::Sent),
            ("Posta inviata", FolderRole::Sent),
            ("已发送", FolderRole::Sent),
            ("寄件備份", FolderRole::Sent),
            ("Borradores", FolderRole::Drafts),
            ("Rascunhos", FolderRole::Drafts),
            ("Черновики", FolderRole::Drafts),
            ("草稿", FolderRole::Drafts),
            ("Archivo", FolderRole::Archive),
            ("Архив", FolderRole::Archive),
            ("封存", FolderRole::Archive),
            ("Courrier indésirable", FolderRole::Junk),
            ("Спам", FolderRole::Junk),
            ("垃圾邮件", FolderRole::Junk),
        ] {
            assert_eq!(role_from_name(name), role, "{name}");
        }
        assert_eq!(
            role_from_attributes(&[NameAttribute::Junk]),
            Some(FolderRole::Junk)
        );
    }

    #[test]
    fn wire_names_reject_controls_and_encode_utf7() {
        assert_eq!(wire_name("Entwürfe").unwrap(), "Entw&APw-rfe");
        assert_eq!(wire_name("a\r\nb"), Err(MailError::InvalidInput));
        assert_eq!(wire_name(""), Err(MailError::InvalidInput));
    }

    #[test]
    fn a_base64_attachment_is_shown_at_its_decoded_size() {
        use base64::Engine as _;
        let real: u64 = 2_119_794;
        let encoded = base64::engine::general_purpose::STANDARD.encode(vec![7u8; real as usize]);
        let mut wire = Vec::new();
        for line in encoded.as_bytes().chunks(76) {
            wire.extend_from_slice(line);
            wire.extend_from_slice(b"\r\n");
        }
        let octets = u32::try_from(wire.len()).unwrap();
        let shown = u64::from(shown_attachment_size(&TransferEncoding::Base64, octets));
        assert!(
            shown.abs_diff(real) * 1000 <= real,
            "shown {shown} is more than 0.1 percent from {real}"
        );
        assert_eq!(shown_attachment_size(&TransferEncoding::Base64, 0), 0);
        assert_eq!(
            u64::from(shown_attachment_size(&TransferEncoding::Base64, u32::MAX)),
            u64::from(u32::MAX) * 57 / 78
        );
    }

    #[test]
    fn other_encodings_are_shown_at_the_octets_the_server_reports() {
        for encoding in [
            TransferEncoding::QuotedPrintable,
            TransferEncoding::SevenBit,
            TransferEncoding::Binary,
        ] {
            assert_eq!(shown_attachment_size(&encoding, 1234), 1234);
            assert_eq!(shown_attachment_size(&encoding, 0), 0);
            assert_eq!(shown_attachment_size(&encoding, u32::MAX), u32::MAX);
        }
    }

    #[tokio::test]
    async fn fetch_message_skips_attachment_bytes_when_bodystructure_present() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let commands_seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let commands_log = Arc::clone(&commands_seen);

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read_half, mut write_half) = stream.into_split();
            let mut reader = BufReader::new(read_half);
            write_half
                .write_all(b"* OK [CAPABILITY IMAP4rev1 AUTH=PLAIN] Ready\r\n")
                .await
                .unwrap();
            let mut line = String::new();
            while reader.read_line(&mut line).await.unwrap() > 0 {
                let trimmed = line.trim().to_string();
                commands_log.lock().unwrap().push(trimmed.clone());
                let tag = trimmed.split_whitespace().next().unwrap_or("A0");
                let upper = trimmed.to_ascii_uppercase();
                if upper.contains(" CAPABILITY") {
                    write_half
                        .write_all(
                            format!("* CAPABILITY IMAP4rev1 AUTH=PLAIN\r\n{tag} OK Capability\r\n")
                                .as_bytes(),
                        )
                        .await
                        .unwrap();
                } else if upper.contains(" LOGIN ") {
                    write_half
                        .write_all(format!("{tag} OK Logged in\r\n").as_bytes())
                        .await
                        .unwrap();
                } else if upper.contains(" SELECT ") || upper.contains(" EXAMINE ") {
                    write_half
                        .write_all(
                            format!(
                                "* 1 EXISTS\r\n* FLAGS (\\Seen)\r\n* OK [UIDVALIDITY 1] UIDs valid\r\n{tag} OK [READ-ONLY] Selected\r\n"
                            )
                            .as_bytes(),
                        )
                        .await
                        .unwrap();
                } else if upper.contains("BODYSTRUCTURE") {
                    let bs = r#"* 1 FETCH (UID 42 BODYSTRUCTURE (("TEXT" "PLAIN" ("CHARSET" "UTF-8") NIL NIL "7BIT" 11 1 NIL NIL NIL)("APPLICATION" "PDF" ("NAME" "big.pdf") NIL NIL "BASE64" 5242880 NIL ("ATTACHMENT" ("FILENAME" "big.pdf")) NIL) "MIXED" ("BOUNDARY" "b") NIL NIL))"#;
                    write_half
                        .write_all(format!("{bs}\r\n{tag} OK Fetch done\r\n").as_bytes())
                        .await
                        .unwrap();
                } else if upper.contains("BODY.PEEK[HEADER]") {
                    let hdr = b"From: alice@example.com\r\nSubject: Lazy test\r\n\r\n";
                    write_half
                        .write_all(
                            format!("* 1 FETCH (UID 42 BODY[HEADER] {{{}}}\r\n", hdr.len())
                                .as_bytes(),
                        )
                        .await
                        .unwrap();
                    write_half.write_all(hdr).await.unwrap();
                    write_half
                        .write_all(format!(")\r\n{tag} OK Fetch done\r\n").as_bytes())
                        .await
                        .unwrap();
                } else if upper.contains("BODY.PEEK[1]") {
                    let txt = b"Hello lazy!";
                    write_half
                        .write_all(
                            format!("* 1 FETCH (UID 42 BODY[1] {{{}}}\r\n", txt.len()).as_bytes(),
                        )
                        .await
                        .unwrap();
                    write_half.write_all(txt).await.unwrap();
                    write_half
                        .write_all(format!(")\r\n{tag} OK Fetch done\r\n").as_bytes())
                        .await
                        .unwrap();
                } else if upper.contains(" LOGOUT") {
                    write_half
                        .write_all(format!("* BYE\r\n{tag} OK Logout\r\n").as_bytes())
                        .await
                        .unwrap();
                    break;
                } else {
                    write_half
                        .write_all(format!("{tag} BAD Unexpected\r\n").as_bytes())
                        .await
                        .unwrap();
                }
                line.clear();
            }
        });

        struct PlainTcpConnector;
        impl Connector for PlainTcpConnector {
            fn connect<'a>(
                &'a self,
                endpoint: &'a Endpoint,
            ) -> crate::BoxFuture<'a, Result<BoxStream>> {
                Box::pin(async move {
                    let stream =
                        tokio::net::TcpStream::connect((endpoint.host.as_str(), endpoint.port))
                            .await
                            .map_err(|_| MailError::Offline)?;
                    Ok(Box::new(stream) as BoxStream)
                })
            }
        }

        let endpoint = Endpoint {
            host: "127.0.0.1".to_string(),
            port,
            security: Security::Tls,
        };
        let mut session = ImapSession::connect(
            &PlainTcpConnector,
            &endpoint,
            "alice",
            &Credential::Password(zeroize::Zeroizing::new("secret".to_string())),
        )
        .await
        .unwrap();

        let body = session
            .fetch_message("INBOX", 42)
            .await
            .unwrap_or_else(|e| {
                panic!(
                    "fetch_message failed: {e:?}; commands seen: {:?}",
                    commands_seen.lock().unwrap()
                )
            });
        assert_eq!(body.text.as_deref(), Some("Hello lazy!"));
        assert_eq!(body.attachments.len(), 1);
        assert_eq!(body.attachments[0].filename, "big.pdf");
        // 5,242,880 encoded octets in base64 are shown at their decoded size.
        assert_eq!(body.attachments[0].size, 3_831_335);
        assert_eq!(body.attachments[0].part, 2);

        session.logout().await;
        server.await.unwrap();

        let log = commands_seen.lock().unwrap();
        assert!(log.iter().any(|c| c.contains("BODYSTRUCTURE")));
        assert!(log.iter().any(|c| c.contains("BODY.PEEK[1]")));
        assert!(!log.iter().any(|c| c.contains("BODY.PEEK[2]")));
        assert!(!log.iter().any(|c| c.contains("BODY.PEEK[]")));
    }

    fn structure_part(kind: PartKind, content_type: &str, content_id: Option<&str>) -> BodyPart {
        BodyPart {
            section: "2".to_string(),
            kind,
            content_type: content_type.to_string(),
            filename: Some("image001.png".to_string()),
            charset: None,
            encoding: TransferEncoding::Base64,
            octets: 12,
            content_id: content_id.map(str::to_owned),
        }
    }

    #[test]
    fn only_small_pictures_with_a_content_id_are_fetched_as_inline_images() {
        let picture = structure_part(PartKind::Attachment, "image/png", Some("<img1@x>"));
        assert_eq!(
            inline_image_cap(&picture),
            Some(wire_cap(&TransferEncoding::Base64, MAX_INLINE_BYTES))
        );
        let nameless = structure_part(PartKind::Other, "image/jpeg", Some("img2@x"));
        assert!(inline_image_cap(&nameless).is_some());
        // No Content-ID, or only its brackets: nothing to match a `cid:` against.
        assert_eq!(
            inline_image_cap(&structure_part(PartKind::Attachment, "image/png", None)),
            None
        );
        assert_eq!(
            inline_image_cap(&structure_part(
                PartKind::Attachment,
                "image/png",
                Some("<>")
            )),
            None
        );
        // Not a picture type the reader shows, or a body part.
        for content_type in ["image/svg+xml", "application/pdf", "text/html"] {
            let part = structure_part(PartKind::Attachment, content_type, Some("<a@x>"));
            assert_eq!(inline_image_cap(&part), None, "{content_type}");
        }
        let calendar = structure_part(PartKind::TextCalendar, "image/png", Some("<a@x>"));
        assert_eq!(inline_image_cap(&calendar), None);
        // Larger on the wire than a kept picture can be.
        let mut huge = structure_part(PartKind::Attachment, "image/png", Some("<a@x>"));
        huge.octets = u32::try_from(wire_cap(&TransferEncoding::Base64, MAX_INLINE_BYTES) + 1)
            .unwrap_or(u32::MAX);
        assert_eq!(inline_image_cap(&huge), None);
    }

    #[test]
    fn an_inline_picture_is_decoded_with_a_bare_content_id_and_bounded() {
        let part = structure_part(PartKind::Attachment, "image/png", Some(" <img1@x> "));
        let image = inline_image_from(&part, b"iVBORw0K\r\nGgo=").unwrap();
        assert_eq!(image.content_id, "img1@x");
        assert_eq!(image.content_type, "image/png");
        assert_eq!(image.data, b"\x89PNG\r\n\x1a\n");
        assert_eq!(inline_image_from(&part, b""), None);
        let mut plain = structure_part(PartKind::Attachment, "image/png", Some("<a@x>"));
        plain.encoding = TransferEncoding::Binary;
        assert_eq!(
            inline_image_from(&plain, &vec![0; MAX_INLINE_BYTES + 1]),
            None
        );
        assert_eq!(
            inline_image_from(&plain, &vec![1; MAX_INLINE_BYTES]).map(|image| image.data.len()),
            Some(MAX_INLINE_BYTES)
        );
    }

    #[tokio::test]
    async fn fetch_message_brings_the_pictures_the_html_shows_by_cid() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let commands_seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let commands_log = Arc::clone(&commands_seen);

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read_half, mut write_half) = stream.into_split();
            let mut reader = BufReader::new(read_half);
            write_half
                .write_all(b"* OK [CAPABILITY IMAP4rev1 AUTH=PLAIN] Ready\r\n")
                .await
                .unwrap();
            let section = |tag: &str, name: &str, bytes: &[u8]| {
                let mut out =
                    format!("* 1 FETCH (UID 42 BODY[{name}] {{{}}}\r\n", bytes.len()).into_bytes();
                out.extend_from_slice(bytes);
                out.extend_from_slice(format!(")\r\n{tag} OK Fetch done\r\n").as_bytes());
                out
            };
            let mut line = String::new();
            while reader.read_line(&mut line).await.unwrap() > 0 {
                let trimmed = line.trim().to_string();
                commands_log.lock().unwrap().push(trimmed.clone());
                let tag = trimmed
                    .split_whitespace()
                    .next()
                    .unwrap_or("A0")
                    .to_string();
                let upper = trimmed.to_ascii_uppercase();
                let answer: Vec<u8> = if upper.contains(" CAPABILITY") {
                    format!("* CAPABILITY IMAP4rev1 AUTH=PLAIN\r\n{tag} OK Capability\r\n")
                        .into_bytes()
                } else if upper.contains(" LOGIN ") {
                    format!("{tag} OK Logged in\r\n").into_bytes()
                } else if upper.contains(" SELECT ") || upper.contains(" EXAMINE ") {
                    format!(
                        "* 1 EXISTS\r\n* FLAGS (\\Seen)\r\n* OK [UIDVALIDITY 1] UIDs valid\r\n{tag} OK [READ-ONLY] Selected\r\n"
                    )
                    .into_bytes()
                } else if upper.contains("BODYSTRUCTURE") {
                    let bs = r#"* 1 FETCH (UID 42 BODYSTRUCTURE (("TEXT" "HTML" ("CHARSET" "UTF-8") NIL NIL "7BIT" 25 1 NIL NIL NIL)("IMAGE" "PNG" ("NAME" "image001.png") "<img1@x>" NIL "BASE64" 12 NIL ("INLINE" ("FILENAME" "image001.png")) NIL)("APPLICATION" "PDF" ("NAME" "big.pdf") NIL NIL "BASE64" 5242880 NIL ("ATTACHMENT" ("FILENAME" "big.pdf")) NIL) "RELATED" ("BOUNDARY" "b") NIL NIL))"#;
                    format!("{bs}\r\n{tag} OK Fetch done\r\n").into_bytes()
                } else if upper.contains("BODY.PEEK[HEADER]") {
                    section(
                        tag.as_str(),
                        "HEADER",
                        &b"From: alice@example.com\r\nSubject: Logo\r\n\r\n"[..],
                    )
                } else if upper.contains("BODY.PEEK[1]") {
                    section(tag.as_str(), "1", &b"<p><img src=\"cid:img1@x\">"[..])
                } else if upper.contains("BODY.PEEK[2]") {
                    section(tag.as_str(), "2", &b"iVBORw0KGgo="[..])
                } else if upper.contains(" LOGOUT") {
                    write_half
                        .write_all(format!("* BYE\r\n{tag} OK Logout\r\n").as_bytes())
                        .await
                        .unwrap();
                    break;
                } else {
                    format!("{tag} BAD Unexpected\r\n").into_bytes()
                };
                write_half.write_all(&answer).await.unwrap();
                line.clear();
            }
        });

        struct PlainTcpConnector;
        impl Connector for PlainTcpConnector {
            fn connect<'a>(
                &'a self,
                endpoint: &'a Endpoint,
            ) -> crate::BoxFuture<'a, Result<BoxStream>> {
                Box::pin(async move {
                    let stream =
                        tokio::net::TcpStream::connect((endpoint.host.as_str(), endpoint.port))
                            .await
                            .map_err(|_| MailError::Offline)?;
                    Ok(Box::new(stream) as BoxStream)
                })
            }
        }

        let endpoint = Endpoint {
            host: "127.0.0.1".to_string(),
            port,
            security: Security::Tls,
        };
        let mut session = ImapSession::connect(
            &PlainTcpConnector,
            &endpoint,
            "alice",
            &Credential::Password(zeroize::Zeroizing::new("secret".to_string())),
        )
        .await
        .unwrap();

        let body = session
            .fetch_message("INBOX", 42)
            .await
            .unwrap_or_else(|e| {
                panic!(
                    "fetch_message failed: {e:?}; commands seen: {:?}",
                    commands_seen.lock().unwrap()
                )
            });
        assert_eq!(body.html.as_deref(), Some("<p><img src=\"cid:img1@x\">"));
        assert_eq!(body.inline_images.len(), 1);
        assert_eq!(body.inline_images[0].content_id, "img1@x");
        assert_eq!(body.inline_images[0].content_type, "image/png");
        assert_eq!(body.inline_images[0].data, b"\x89PNG\r\n\x1a\n");
        let picture = body.attachments.iter().find(|a| a.part == 2).unwrap();
        assert!(picture.inline);
        assert_eq!(picture.content_id.as_deref(), Some("<img1@x>"));
        let file = body.attachments.iter().find(|a| a.part == 3).unwrap();
        assert!(!file.inline);

        session.logout().await;
        server.await.unwrap();

        let log = commands_seen.lock().unwrap();
        assert!(log.iter().any(|c| c.contains("BODY.PEEK[2]")));
        // The real file is still read only when asked for, and the message is never read whole.
        assert!(!log.iter().any(|c| c.contains("BODY.PEEK[3]")));
        assert!(!log.iter().any(|c| c.contains("BODY.PEEK[]")));
    }

    #[tokio::test]
    async fn fetch_attachment_downloads_base64_and_qp_and_refuses_oversized() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let commands_seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let commands_log = Arc::clone(&commands_seen);

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read_half, mut write_half) = stream.into_split();
            let mut reader = BufReader::new(read_half);
            write_half
                .write_all(b"* OK [CAPABILITY IMAP4rev1 AUTH=PLAIN] Ready\r\n")
                .await
                .unwrap();
            let mut line = String::new();
            while reader.read_line(&mut line).await.unwrap() > 0 {
                let trimmed = line.trim().to_string();
                commands_log.lock().unwrap().push(trimmed.clone());
                let tag = trimmed.split_whitespace().next().unwrap_or("A0");
                let upper = trimmed.to_ascii_uppercase();
                if upper.contains(" CAPABILITY") {
                    write_half
                        .write_all(
                            format!("* CAPABILITY IMAP4rev1 AUTH=PLAIN\r\n{tag} OK Capability\r\n")
                                .as_bytes(),
                        )
                        .await
                        .unwrap();
                } else if upper.contains(" LOGIN ") {
                    write_half
                        .write_all(format!("{tag} OK Logged in\r\n").as_bytes())
                        .await
                        .unwrap();
                } else if upper.contains(" SELECT ") || upper.contains(" EXAMINE ") {
                    write_half
                        .write_all(
                            format!(
                                "* 1 EXISTS\r\n* FLAGS (\\Seen)\r\n* OK [UIDVALIDITY 1] UIDs valid\r\n{tag} OK [READ-ONLY] Selected\r\n"
                            )
                            .as_bytes(),
                        )
                        .await
                        .unwrap();
                } else if upper.contains("BODYSTRUCTURE") {
                    let bs = r#"* 1 FETCH (UID 42 BODYSTRUCTURE (("TEXT" "PLAIN" ("CHARSET" "UTF-8") NIL NIL "7BIT" 5 1 NIL NIL NIL)("APPLICATION" "OCTET-STREAM" ("NAME" "data.bin") NIL NIL "BASE64" 8 NIL ("ATTACHMENT" ("FILENAME" "data.bin")) NIL)("TEXT" "CSV" ("NAME" "note.csv") NIL NIL "QUOTED-PRINTABLE" 12 1 NIL ("ATTACHMENT" ("FILENAME" "note.csv")) NIL) "MIXED" ("BOUNDARY" "b") NIL NIL))"#;
                    write_half
                        .write_all(format!("{bs}\r\n{tag} OK Fetch done\r\n").as_bytes())
                        .await
                        .unwrap();
                } else if upper.contains("BODY.PEEK[2]") {
                    let b64 = b"aGVsbG8h"; // "hello!"
                    write_half
                        .write_all(
                            format!("* 1 FETCH (UID 42 BODY[2] {{{}}}\r\n", b64.len()).as_bytes(),
                        )
                        .await
                        .unwrap();
                    write_half.write_all(b64).await.unwrap();
                    write_half
                        .write_all(format!(")\r\n{tag} OK Fetch done\r\n").as_bytes())
                        .await
                        .unwrap();
                } else if upper.contains("BODY.PEEK[3]") {
                    let qp = b"a=3D1";
                    write_half
                        .write_all(
                            format!("* 1 FETCH (UID 42 BODY[3] {{{}}}\r\n", qp.len()).as_bytes(),
                        )
                        .await
                        .unwrap();
                    write_half.write_all(qp).await.unwrap();
                    write_half
                        .write_all(format!(")\r\n{tag} OK Fetch done\r\n").as_bytes())
                        .await
                        .unwrap();
                } else if upper.contains(" LOGOUT") {
                    write_half
                        .write_all(format!("* BYE\r\n{tag} OK Logout\r\n").as_bytes())
                        .await
                        .unwrap();
                    break;
                } else {
                    write_half
                        .write_all(format!("{tag} BAD Unexpected\r\n").as_bytes())
                        .await
                        .unwrap();
                }
                line.clear();
            }
        });

        struct PlainTcpConnector;
        impl Connector for PlainTcpConnector {
            fn connect<'a>(
                &'a self,
                endpoint: &'a Endpoint,
            ) -> crate::BoxFuture<'a, Result<BoxStream>> {
                Box::pin(async move {
                    let stream =
                        tokio::net::TcpStream::connect((endpoint.host.as_str(), endpoint.port))
                            .await
                            .map_err(|_| MailError::Offline)?;
                    Ok(Box::new(stream) as BoxStream)
                })
            }
        }

        let endpoint = Endpoint {
            host: "127.0.0.1".to_string(),
            port,
            security: Security::Tls,
        };
        let mut session = ImapSession::connect(
            &PlainTcpConnector,
            &endpoint,
            "alice",
            &Credential::Password(zeroize::Zeroizing::new("secret".to_string())),
        )
        .await
        .unwrap();

        let (info2, bytes2) = session
            .fetch_attachment("INBOX", 42, 2)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(info2.filename, "data.bin");
        assert_eq!(bytes2, b"hello!");

        let (info3, bytes3) = session
            .fetch_attachment("INBOX", 42, 3)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(info3.filename, "note.csv");
        assert_eq!(bytes3, b"a=1");

        // Missing part index falls back cleanly (Ok(None)).
        assert!(session
            .fetch_attachment("INBOX", 42, 99)
            .await
            .unwrap()
            .is_none());

        // Oversized decoded part is refused.
        let err = session
            .fetch_decoded_part("INBOX", 42, "2", &TransferEncoding::Base64, 3)
            .await
            .unwrap_err();
        assert_eq!(err, MailError::TooLarge);

        session.logout().await;
        server.await.unwrap();

        let log = commands_seen.lock().unwrap();
        assert!(log.iter().any(|c| c.contains("BODY.PEEK[2]")));
        assert!(log.iter().any(|c| c.contains("BODY.PEEK[3]")));
        assert!(!log.iter().any(|c| c.contains("BODY.PEEK[]")));
    }
}
