//! Fork-owned (T-0025, T-055): the local mail cache in `fork.sqlite`. Accounts
//! (no secrets), folders with UIDVALIDITY/HIGHESTMODSEQ, message headers with
//! flags (snippets are never stored), and sealed bodies cached on demand under a
//! total budget.
//!
//! The store keeps plain header rows and opaque sealed body bytes;
//! `zephium-mail` types are mapped and sealed/opened by the caller.

use rusqlite::{params, Connection, OptionalExtension};

mod scheduled;
pub use scheduled::{ScheduledRecord, MAX_SCHEDULED, MAX_SCHEDULED_SEALED_BYTES};

/// The result of a cache operation, so callers need no SQLite dependency.
pub type CacheResult<T> = rusqlite::Result<T>;

/// Accounts kept.
pub const MAX_MAIL_ACCOUNTS: usize = 16;
/// Header rows kept per folder; the lowest UIDs go first.
pub const MAX_CACHED_MESSAGES_PER_FOLDER: usize = 20_000;
/// Bytes of cached bodies in total; the least recently cached go first.
pub const MAX_CACHED_BODY_BYTES: i64 = 256 * 1024 * 1024;
/// Largest body this cache accepts for one message.
pub const MAX_CACHED_BODY_BYTES_PER_MESSAGE: usize = 4 * 1024 * 1024 + 256 * 1024;
/// Largest sealed body blob this cache accepts for one message.
pub const MAX_SEALED_BODY_BYTES: usize = MAX_CACHED_BODY_BYTES_PER_MESSAGE + 64;
/// Folders kept per account.
pub const MAX_CACHED_FOLDERS: usize = 512;

/// A stored account.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MailAccountRecord {
    /// Account id.
    pub id: String,
    /// Display name.
    pub display_name: String,
    /// Address.
    pub email: String,
    /// IMAP host.
    pub imap_host: String,
    /// IMAP port.
    pub imap_port: u16,
    /// `tls` or `starttls`.
    pub imap_security: String,
    /// SMTP host.
    pub smtp_host: String,
    /// SMTP port.
    pub smtp_port: u16,
    /// `tls` or `starttls`.
    pub smtp_security: String,
    /// Login name.
    pub username: String,
    /// `#rrggbb`.
    pub colour: String,
    /// Signature text.
    pub signature: String,
    /// Append sent mail to Sent.
    pub save_sent_copy: bool,
}

/// A stored folder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MailFolderRecord {
    /// Decoded path.
    pub path: String,
    /// Last segment.
    pub name: String,
    /// Hierarchy delimiter.
    pub delimiter: Option<String>,
    /// Role text (`inbox`, `sent`, ...).
    pub role: String,
    /// Unread count.
    pub unread: u32,
    /// Message count.
    pub total: u32,
    /// UIDVALIDITY.
    pub uid_validity: Option<u32>,
    /// UIDNEXT.
    pub uid_next: Option<u32>,
    /// HIGHESTMODSEQ.
    pub highest_modseq: Option<u64>,
    /// Selectable.
    pub selectable: bool,
}

/// A stored header row. Address lists and references are JSON text.
#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct MailMessageRecord {
    /// UID.
    pub uid: u32,
    /// Message-ID.
    pub message_id: Option<String>,
    /// Subject.
    pub subject: String,
    /// From as JSON.
    pub from_json: String,
    /// To as JSON.
    pub to_json: String,
    /// Cc as JSON.
    pub cc_json: String,
    /// Unix seconds.
    pub date: Option<i64>,
    /// Bit 0 seen, 1 flagged, 2 answered, 3 draft, 4 deleted.
    pub flags: u8,
    /// RFC822 size.
    pub size: u32,
    /// Attachment hint.
    pub has_attachments: bool,
    /// Snippet.
    pub snippet: String,
    /// In-Reply-To.
    pub in_reply_to: Option<String>,
    /// References as JSON.
    pub references_json: String,
}

/// Header rows read for one contact lookup, newest first.
pub const MAX_CONTACT_SCAN_ROWS: usize = 5_000;
/// Longest contact prefix searched, in bytes.
pub const MAX_CONTACT_PREFIX_BYTES: usize = 64;
/// Contacts returned for one lookup.
pub const MAX_CONTACT_RESULTS: u32 = 20;

/// An address seen in cached mail, for suggestions while writing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MailContact {
    /// The most recent display name seen with this address.
    pub name: Option<String>,
    /// The address, as last written.
    pub email: String,
    /// Times seen in the scanned mail.
    pub count: u32,
    /// Unix seconds of the newest message it appeared in.
    pub last: i64,
}

/// A single hit returned by [`MailCache::search_cached`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MailSearchHit {
    /// Owning account identifier.
    pub account_id: String,
    /// Folder path containing the message.
    pub folder: String,
    /// Cached message header record.
    pub message: MailMessageRecord,
}

/// Maximum number of terms kept from a local search query.
const MAX_SEARCH_TERMS: usize = 8;
/// Maximum character length of a single local search term.
const MAX_SEARCH_TERM_CHARS: usize = 64;
/// Maximum number of hits returned by [`MailCache::search_cached`].
pub const MAX_SEARCH_RESULTS: usize = 200;
/// Most text of one decrypted message kept in the word index (T-712), in bytes.
pub const MAX_DECRYPTED_INDEX_BYTES: usize = 256 * 1024;

#[derive(serde::Deserialize)]
struct StoredAddress {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    email: String,
}

/// The cache over one connection.
pub struct MailCache<'a> {
    conn: &'a mut Connection,
}

const MESSAGE_COLUMNS: &str = "uid, message_id, subject, from_json, to_json, cc_json, date, flags, size, has_attachments, snippet, in_reply_to, references_json";

const MESSAGE_COLUMNS_ALIASED: &str = "m.uid, m.message_id, m.subject, m.from_json, m.to_json, m.cc_json, m.date, m.flags, m.size, m.has_attachments, m.snippet, m.in_reply_to, m.references_json";

fn address_text(json: &str) -> String {
    let Ok(addresses) = serde_json::from_str::<Vec<StoredAddress>>(json) else {
        return String::new();
    };
    let mut parts = Vec::with_capacity(addresses.len() * 2);
    for addr in addresses {
        if let Some(name) = addr
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(name.to_owned());
        }
        let email = addr.email.trim();
        if !email.is_empty() {
            parts.push(email.to_owned());
        }
    }
    parts.join(" ")
}

fn sanitise_fts_query(query: &str) -> Option<String> {
    let mut terms = Vec::with_capacity(MAX_SEARCH_TERMS);
    for raw in query.split_whitespace() {
        if terms.len() >= MAX_SEARCH_TERMS {
            break;
        }
        let cleaned: String = raw
            .chars()
            .filter(|c| !c.is_control() && *c != '"')
            .take(MAX_SEARCH_TERM_CHARS)
            .collect();
        if !cleaned.is_empty() {
            terms.push(format!("\"{cleaned}\""));
        }
    }
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" "))
    }
}

/// Fork (T-700): a parsed Mail search for the local index. `before` and
/// `after` are unix seconds (before is exclusive, after inclusive).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MailSearchFilter {
    /// Free words, over subject, sender and recipients.
    pub text: Vec<String>,
    /// Words the sender must hold.
    pub from: Vec<String>,
    /// Words the recipients (To and Cc) must hold.
    pub to: Vec<String>,
    /// Words the subject must hold.
    pub subject: Vec<String>,
    /// Only messages with attachments.
    pub has_attachment: bool,
    /// Sent before this time.
    pub before: Option<i64>,
    /// Sent at or after this time.
    pub after: Option<i64>,
}

/// One FTS term, quoted, without quotes or control characters.
fn fts_term(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .take(MAX_SEARCH_TERM_CHARS)
        .collect();
    let cleaned = cleaned.trim();
    (!cleaned.is_empty()).then(|| format!("\"{cleaned}\""))
}

/// The FTS5 query of a filter, column filters included, or None when the
/// filter has no words (dates and attachments alone).
fn filter_fts_query(filter: &MailSearchFilter) -> Option<String> {
    let columns: [(&str, &Vec<String>); 4] = [
        ("", &filter.text),
        ("sender : ", &filter.from),
        ("recipients : ", &filter.to),
        ("subject : ", &filter.subject),
    ];
    let mut terms = Vec::new();
    for (column, words) in columns {
        for word in words {
            if terms.len() >= MAX_SEARCH_TERMS {
                break;
            }
            if let Some(term) = fts_term(word) {
                terms.push(format!("{column}{term}"));
            }
        }
    }
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// The free words of a filter as an FTS query for the decrypted-mail word
/// index (T-712), which has one column. Only a filter of free words reaches
/// it: `from:`, `to:` and `subject:` name header columns it does not hold.
fn body_fts_query(filter: &MailSearchFilter) -> Option<String> {
    if !filter.from.is_empty() || !filter.to.is_empty() || !filter.subject.is_empty() {
        return None;
    }
    let terms: Vec<String> = filter
        .text
        .iter()
        .take(MAX_SEARCH_TERMS)
        .filter_map(|word| fts_term(word))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

fn index_message(
    tx: &rusqlite::Transaction<'_>,
    account_id: &str,
    folder: &str,
    row: &MailMessageRecord,
) -> rusqlite::Result<()> {
    let sender = address_text(&row.from_json);
    let to_text = address_text(&row.to_json);
    let cc_text = address_text(&row.cc_json);
    let recipients = match (to_text.is_empty(), cc_text.is_empty()) {
        (true, true) => String::new(),
        (false, true) => to_text,
        (true, false) => cc_text,
        (false, false) => format!("{to_text} {cc_text}"),
    };
    let existing: Option<i64> = tx
        .query_row(
            "SELECT rowid FROM mail_search_map WHERE account_id = ?1 AND folder = ?2 AND uid = ?3",
            params![account_id, folder, row.uid],
            |r| r.get(0),
        )
        .optional()?;
    let rowid = if let Some(rowid) = existing {
        tx.execute("DELETE FROM mail_search WHERE rowid = ?1", [rowid])?;
        rowid
    } else {
        tx.execute(
            "INSERT INTO mail_search_map(account_id, folder, uid) VALUES (?1, ?2, ?3)",
            params![account_id, folder, row.uid],
        )?;
        tx.last_insert_rowid()
    };
    tx.execute(
        "INSERT INTO mail_search(rowid, subject, sender, recipients) VALUES (?1, ?2, ?3, ?4)",
        params![rowid, row.subject, sender, recipients],
    )?;
    Ok(())
}

fn delete_search_for_account(
    tx: &rusqlite::Transaction<'_>,
    account_id: &str,
) -> rusqlite::Result<()> {
    tx.execute(
        "DELETE FROM mail_search WHERE rowid IN (SELECT rowid FROM mail_search_map WHERE account_id = ?1)",
        [account_id],
    )?;
    tx.execute(
        "DELETE FROM mail_search_map WHERE account_id = ?1",
        [account_id],
    )?;
    tx.execute(
        "INSERT INTO mail_search(mail_search) VALUES('optimize')",
        [],
    )?;
    Ok(())
}

fn delete_search_for_folder(
    tx: &rusqlite::Transaction<'_>,
    account_id: &str,
    folder: &str,
    optimize: bool,
) -> rusqlite::Result<()> {
    tx.execute(
        "DELETE FROM mail_search WHERE rowid IN (SELECT rowid FROM mail_search_map WHERE account_id = ?1 AND folder = ?2)",
        params![account_id, folder],
    )?;
    tx.execute(
        "DELETE FROM mail_search_map WHERE account_id = ?1 AND folder = ?2",
        params![account_id, folder],
    )?;
    if optimize {
        tx.execute(
            "INSERT INTO mail_search(mail_search) VALUES('optimize')",
            [],
        )?;
    }
    Ok(())
}

fn delete_search_for_uid(
    tx: &rusqlite::Transaction<'_>,
    account_id: &str,
    folder: &str,
    uid: u32,
) -> rusqlite::Result<()> {
    tx.execute(
        "DELETE FROM mail_search WHERE rowid IN (SELECT rowid FROM mail_search_map WHERE account_id = ?1 AND folder = ?2 AND uid = ?3)",
        params![account_id, folder, uid],
    )?;
    tx.execute(
        "DELETE FROM mail_search_map WHERE account_id = ?1 AND folder = ?2 AND uid = ?3",
        params![account_id, folder, uid],
    )?;
    Ok(())
}

fn message_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MailMessageRecord> {
    Ok(MailMessageRecord {
        uid: row.get(0)?,
        message_id: row.get(1)?,
        subject: row.get(2)?,
        from_json: row.get(3)?,
        to_json: row.get(4)?,
        cc_json: row.get(5)?,
        date: row.get(6)?,
        flags: row.get(7)?,
        size: row.get(8)?,
        has_attachments: row.get(9)?,
        snippet: row.get(10)?,
        in_reply_to: row.get(11)?,
        references_json: row.get(12)?,
    })
}

/// The address starts with the prefix, or a word of the name does.
fn contact_matches(prefix: &str, email: &str, name: Option<&str>) -> bool {
    email.starts_with(prefix)
        || name.is_some_and(|name| {
            let name = name.to_lowercase();
            name.starts_with(prefix) || name.split_whitespace().any(|word| word.starts_with(prefix))
        })
}

impl<'a> MailCache<'a> {
    /// Wraps a meta-database connection.
    pub fn new(conn: &'a mut Connection) -> Self {
        Self { conn }
    }

    /// Accounts in the order they were added.
    pub fn accounts(&self) -> rusqlite::Result<Vec<MailAccountRecord>> {
        self.conn
            .prepare_cached(
                "SELECT id, display_name, email, imap_host, imap_port, imap_security, smtp_host,
                        smtp_port, smtp_security, username, colour, signature, save_sent_copy
                 FROM mail_accounts ORDER BY position, id",
            )?
            .query_map([], |row| {
                Ok(MailAccountRecord {
                    id: row.get(0)?,
                    display_name: row.get(1)?,
                    email: row.get(2)?,
                    imap_host: row.get(3)?,
                    imap_port: row.get(4)?,
                    imap_security: row.get(5)?,
                    smtp_host: row.get(6)?,
                    smtp_port: row.get(7)?,
                    smtp_security: row.get(8)?,
                    username: row.get(9)?,
                    colour: row.get(10)?,
                    signature: row.get(11)?,
                    save_sent_copy: row.get(12)?,
                })
            })?
            .collect()
    }

    /// One account.
    pub fn account(&self, id: &str) -> rusqlite::Result<Option<MailAccountRecord>> {
        Ok(self
            .accounts()?
            .into_iter()
            .find(|account| account.id == id))
    }

    /// Adds an account or replaces the one with the same id. False when the
    /// account limit is reached for a new id.
    pub fn save_account(&mut self, account: &MailAccountRecord) -> rusqlite::Result<bool> {
        let tx = self.conn.transaction()?;
        let existing: Option<i64> = tx
            .query_row(
                "SELECT position FROM mail_accounts WHERE id = ?1",
                [&account.id],
                |row| row.get(0),
            )
            .optional()?;
        let position = match existing {
            Some(position) => position,
            None => {
                let count: i64 =
                    tx.query_row("SELECT count(*) FROM mail_accounts", [], |r| r.get(0))?;
                if count >= MAX_MAIL_ACCOUNTS as i64 {
                    return Ok(false);
                }
                tx.query_row(
                    "SELECT coalesce(max(position) + 1, 0) FROM mail_accounts",
                    [],
                    |r| r.get(0),
                )?
            }
        };
        tx.execute(
            "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                 imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature, save_sent_copy)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET
                 display_name = excluded.display_name, email = excluded.email,
                 imap_host = excluded.imap_host, imap_port = excluded.imap_port,
                 imap_security = excluded.imap_security, smtp_host = excluded.smtp_host,
                 smtp_port = excluded.smtp_port, smtp_security = excluded.smtp_security,
                 username = excluded.username, colour = excluded.colour,
                 signature = excluded.signature, save_sent_copy = excluded.save_sent_copy",
            params![
                account.id,
                position,
                account.display_name,
                account.email,
                account.imap_host,
                account.imap_port,
                account.imap_security,
                account.smtp_host,
                account.smtp_port,
                account.smtp_security,
                account.username,
                account.colour,
                account.signature,
                account.save_sent_copy,
            ],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Removes an account and everything cached for it.
    pub fn remove_account(&mut self, id: &str) -> rusqlite::Result<bool> {
        let tx = self.conn.transaction()?;
        delete_search_for_account(&tx, id)?;
        tx.execute("DELETE FROM mail_messages WHERE account_id = ?1", [id])?;
        tx.execute("DELETE FROM mail_folders WHERE account_id = ?1", [id])?;
        let removed = tx.execute("DELETE FROM mail_accounts WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(removed > 0)
    }

    /// Folders of an account.
    pub fn folders(&self, account_id: &str) -> rusqlite::Result<Vec<MailFolderRecord>> {
        self.conn
            .prepare_cached(
                "SELECT path, name, delimiter, role, unread, total, uid_validity, uid_next,
                        highest_modseq, selectable
                 FROM mail_folders WHERE account_id = ?1 ORDER BY path",
            )?
            .query_map([account_id], |row| {
                Ok(MailFolderRecord {
                    path: row.get(0)?,
                    name: row.get(1)?,
                    delimiter: row.get(2)?,
                    role: row.get(3)?,
                    unread: row.get(4)?,
                    total: row.get(5)?,
                    uid_validity: row.get(6)?,
                    uid_next: row.get(7)?,
                    highest_modseq: row
                        .get::<_, Option<i64>>(8)?
                        .map(|v| u64::try_from(v).unwrap_or(0)),
                    selectable: row.get(9)?,
                })
            })?
            .collect()
    }

    /// Replaces the folder list. A folder whose UIDVALIDITY changed loses its
    /// cached messages (their UIDs no longer mean anything); folders the
    /// server no longer lists are dropped with their messages.
    pub fn replace_folders(
        &mut self,
        account_id: &str,
        folders: &[MailFolderRecord],
    ) -> rusqlite::Result<()> {
        if folders.len() > MAX_CACHED_FOLDERS {
            return Err(rusqlite::Error::InvalidParameterCount(
                folders.len(),
                MAX_CACHED_FOLDERS,
            ));
        }
        let tx = self.conn.transaction()?;
        let known: std::collections::HashMap<String, Option<u32>> = tx
            .prepare("SELECT path, uid_validity FROM mail_folders WHERE account_id = ?1")?
            .query_map([account_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for folder in folders {
            if let Some(Some(old)) = known.get(&folder.path) {
                if folder.uid_validity.is_some_and(|new| new != *old) {
                    delete_search_for_folder(&tx, account_id, &folder.path, false)?;
                    tx.execute(
                        "DELETE FROM mail_messages WHERE account_id = ?1 AND folder = ?2",
                        params![account_id, folder.path],
                    )?;
                }
            }
            tx.execute(
                "INSERT INTO mail_folders(account_id, path, name, delimiter, role, unread, total,
                     uid_validity, uid_next, highest_modseq, selectable)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(account_id, path) DO UPDATE SET
                     name = excluded.name, delimiter = excluded.delimiter, role = excluded.role,
                     unread = excluded.unread, total = excluded.total,
                     uid_validity = excluded.uid_validity, uid_next = excluded.uid_next,
                     highest_modseq = excluded.highest_modseq, selectable = excluded.selectable",
                params![
                    account_id,
                    folder.path,
                    folder.name,
                    folder.delimiter,
                    folder.role,
                    folder.unread,
                    folder.total,
                    folder.uid_validity,
                    folder.uid_next,
                    folder
                        .highest_modseq
                        .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
                    folder.selectable,
                ],
            )?;
        }
        let keep: std::collections::HashSet<&str> =
            folders.iter().map(|f| f.path.as_str()).collect();
        for path in known.keys().filter(|path| !keep.contains(path.as_str())) {
            delete_search_for_folder(&tx, account_id, path, true)?;
            tx.execute(
                "DELETE FROM mail_messages WHERE account_id = ?1 AND folder = ?2",
                params![account_id, path],
            )?;
            tx.execute(
                "DELETE FROM mail_folders WHERE account_id = ?1 AND path = ?2",
                params![account_id, path],
            )?;
        }
        tx.commit()
    }

    /// Stores a page of headers read at `uid_validity`. Bodies already cached
    /// for a UID survive a header refresh.
    pub fn store_headers(
        &mut self,
        account_id: &str,
        folder: &str,
        uid_validity: Option<u32>,
        rows: &[MailMessageRecord],
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        if let Some(new) = uid_validity {
            let old: Option<Option<u32>> = tx
                .query_row(
                    "SELECT uid_validity FROM mail_folders WHERE account_id = ?1 AND path = ?2",
                    params![account_id, folder],
                    |row| row.get(0),
                )
                .optional()?;
            if matches!(old, Some(Some(old)) if old != new) {
                delete_search_for_folder(&tx, account_id, folder, false)?;
                tx.execute(
                    "DELETE FROM mail_messages WHERE account_id = ?1 AND folder = ?2",
                    params![account_id, folder],
                )?;
            }
            tx.execute(
                "UPDATE mail_folders SET uid_validity = ?3 WHERE account_id = ?1 AND path = ?2",
                params![account_id, folder, new],
            )?;
        }
        {
            let mut insert = tx.prepare_cached(
                "INSERT INTO mail_messages(account_id, folder, uid, message_id, subject, from_json,
                     to_json, cc_json, date, flags, size, has_attachments, snippet, in_reply_to, references_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                 ON CONFLICT(account_id, folder, uid) DO UPDATE SET
                     message_id = excluded.message_id, subject = excluded.subject,
                     from_json = excluded.from_json, to_json = excluded.to_json,
                     cc_json = excluded.cc_json, date = excluded.date, flags = excluded.flags,
                     size = excluded.size, has_attachments = excluded.has_attachments,
                     snippet = excluded.snippet, in_reply_to = excluded.in_reply_to,
                     references_json = excluded.references_json",
            )?;
            for row in rows {
                insert.execute(params![
                    account_id,
                    folder,
                    row.uid,
                    row.message_id,
                    row.subject,
                    row.from_json,
                    row.to_json,
                    row.cc_json,
                    row.date,
                    row.flags,
                    row.size,
                    row.has_attachments,
                    // A snippet is the start of the body; never store it in plain text.
                    "",
                    row.in_reply_to,
                    row.references_json,
                ])?;
                index_message(&tx, account_id, folder, row)?;
            }
        }
        tx.execute(
            "DELETE FROM mail_search WHERE rowid IN (
                 SELECT rowid FROM mail_search_map
                 WHERE account_id = ?1 AND folder = ?2 AND uid IN (
                     SELECT uid FROM mail_messages WHERE account_id = ?1 AND folder = ?2
                     ORDER BY uid DESC LIMIT -1 OFFSET ?3
                 )
             )",
            params![account_id, folder, MAX_CACHED_MESSAGES_PER_FOLDER as i64],
        )?;
        tx.execute(
            "DELETE FROM mail_search_map
             WHERE account_id = ?1 AND folder = ?2 AND uid IN (
                 SELECT uid FROM mail_messages WHERE account_id = ?1 AND folder = ?2
                 ORDER BY uid DESC LIMIT -1 OFFSET ?3
             )",
            params![account_id, folder, MAX_CACHED_MESSAGES_PER_FOLDER as i64],
        )?;
        tx.execute(
            "DELETE FROM mail_messages WHERE account_id = ?1 AND folder = ?2 AND uid IN (
                 SELECT uid FROM mail_messages WHERE account_id = ?1 AND folder = ?2
                 ORDER BY uid DESC LIMIT -1 OFFSET ?3)",
            params![account_id, folder, MAX_CACHED_MESSAGES_PER_FOLDER as i64],
        )?;
        tx.commit()
    }

    /// Cached headers, newest UID first; `before_uid` is exclusive.
    pub fn cached_headers(
        &self,
        account_id: &str,
        folder: &str,
        before_uid: Option<u32>,
        limit: u32,
    ) -> rusqlite::Result<Vec<MailMessageRecord>> {
        let sql = format!(
            "SELECT {MESSAGE_COLUMNS} FROM mail_messages
             WHERE account_id = ?1 AND folder = ?2 AND uid < ?3
             ORDER BY uid DESC LIMIT ?4"
        );
        self.conn
            .prepare_cached(&sql)?
            .query_map(
                params![
                    account_id,
                    folder,
                    before_uid.map_or(i64::MAX, i64::from),
                    i64::from(limit.min(200))
                ],
                message_row,
            )?
            .collect()
    }

    /// Addresses from cached mail that start with `prefix` (on the address or
    /// on a word of the name), best first: recipients of sent mail and senders
    /// of received mail, weighted by how often and how recently they appear.
    /// Reads only the cache (at most [`MAX_CONTACT_SCAN_ROWS`] header rows) and
    /// returns at most `limit.min(MAX_CONTACT_RESULTS)` entries. Junk, trash
    /// and the accounts' own addresses are left out.
    pub fn contacts(&self, prefix: &str, limit: u32) -> rusqlite::Result<Vec<MailContact>> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| {
                i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
            });
        self.contacts_at(prefix, limit, now)
    }

    /// [`Self::contacts`] with the clock given, for tests.
    pub fn contacts_at(
        &self,
        prefix: &str,
        limit: u32,
        now: i64,
    ) -> rusqlite::Result<Vec<MailContact>> {
        let wanted = prefix.trim().to_lowercase();
        if wanted.is_empty()
            || wanted.len() > MAX_CONTACT_PREFIX_BYTES
            || wanted.chars().any(char::is_control)
        {
            return Ok(Vec::new());
        }
        let limit = limit.clamp(1, MAX_CONTACT_RESULTS) as usize;
        let own: Vec<String> = self
            .conn
            .prepare_cached("SELECT lower(email) FROM mail_accounts")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        // A pre-filter only: the exact test below decides.
        let like = format!(
            "%{}%",
            wanted
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut statement = self.conn.prepare_cached(
            "SELECT m.from_json, m.to_json, m.cc_json, m.date, f.role
             FROM mail_messages m
             JOIN mail_folders f ON f.account_id = m.account_id AND f.path = m.folder
             WHERE f.role NOT IN ('junk', 'trash')
               AND (m.from_json LIKE ?1 ESCAPE '\\' OR m.to_json LIKE ?1 ESCAPE '\\'
                    OR m.cc_json LIKE ?1 ESCAPE '\\')
             ORDER BY m.date DESC LIMIT ?2",
        )?;
        struct Seen {
            contact: MailContact,
            score: f64,
        }
        let mut seen: Vec<Seen> = Vec::new();
        let mut rows = statement.query(params![like, MAX_CONTACT_SCAN_ROWS as i64])?;
        while let Some(row) = rows.next()? {
            let (from, to, cc): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
            let date: Option<i64> = row.get(3)?;
            let role: String = row.get(4)?;
            let sent = role == "sent";
            let lists: &[&String] = if sent { &[&to, &cc] } else { &[&from] };
            let when = date.unwrap_or(0);
            let age_days = (now.saturating_sub(when).max(0) as f64) / 86_400.0;
            // Each sighting counts one, fading with age; mail I wrote counts double.
            let weight = (if sent { 2.0 } else { 1.0 }) / (1.0 + age_days / 90.0);
            for list in lists {
                let Ok(addresses) = serde_json::from_str::<Vec<StoredAddress>>(list) else {
                    continue;
                };
                for address in addresses {
                    let email = address.email.trim();
                    let lower = email.to_lowercase();
                    if email.is_empty()
                        || email.len() > 254
                        || email.chars().any(|c| c.is_control() || c.is_whitespace())
                        || own.contains(&lower)
                        || !contact_matches(&wanted, &lower, address.name.as_deref())
                    {
                        continue;
                    }
                    let name = address
                        .name
                        .as_deref()
                        .map(str::trim)
                        .filter(|name| !name.is_empty() && name.len() <= 256)
                        .map(str::to_owned);
                    match seen
                        .iter_mut()
                        .find(|entry| entry.contact.email.to_lowercase() == lower)
                    {
                        Some(entry) => {
                            entry.contact.count = entry.contact.count.saturating_add(1);
                            entry.contact.last = entry.contact.last.max(when);
                            entry.score += weight;
                            // Rows arrive newest first: keep the newest name.
                            if entry.contact.name.is_none() {
                                entry.contact.name = name;
                            }
                        }
                        None => seen.push(Seen {
                            contact: MailContact {
                                name,
                                email: email.to_owned(),
                                count: 1,
                                last: when,
                            },
                            score: weight,
                        }),
                    }
                }
            }
        }
        seen.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then(b.contact.last.cmp(&a.contact.last))
                .then_with(|| a.contact.email.cmp(&b.contact.email))
        });
        Ok(seen
            .into_iter()
            .take(limit)
            .map(|entry| entry.contact)
            .collect())
    }

    /// Updates the cached flags of one message.
    pub fn set_flags(
        &mut self,
        account_id: &str,
        folder: &str,
        uid: u32,
        flags: u8,
    ) -> rusqlite::Result<bool> {
        Ok(self.conn.execute(
            "UPDATE mail_messages SET flags = ?4 WHERE account_id = ?1 AND folder = ?2 AND uid = ?3",
            params![account_id, folder, uid, flags],
        )? > 0)
    }

    /// Sets or clears one flag bit on cached messages, leaving the others.
    pub fn update_flag_bit(
        &mut self,
        account_id: &str,
        folder: &str,
        uids: &[u32],
        bit: u8,
        on: bool,
    ) -> rusqlite::Result<usize> {
        let sql = if on {
            "UPDATE mail_messages SET flags = flags | ?4 WHERE account_id = ?1 AND folder = ?2 AND uid = ?3"
        } else {
            "UPDATE mail_messages SET flags = flags & ~?4 WHERE account_id = ?1 AND folder = ?2 AND uid = ?3"
        };
        let tx = self.conn.transaction()?;
        let mut changed = 0;
        for uid in uids {
            changed += tx.execute(sql, params![account_id, folder, uid, bit])?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Drops messages from the cache (after a move, delete or expunge).
    pub fn remove_messages(
        &mut self,
        account_id: &str,
        folder: &str,
        uids: &[u32],
    ) -> rusqlite::Result<usize> {
        let tx = self.conn.transaction()?;
        let mut removed = 0;
        for uid in uids {
            delete_search_for_uid(&tx, account_id, folder, *uid)?;
            removed += tx.execute(
                "DELETE FROM mail_messages WHERE account_id = ?1 AND folder = ?2 AND uid = ?3",
                params![account_id, folder, uid],
            )?;
        }
        tx.commit()?;
        Ok(removed)
    }

    /// Drops one message the server no longer has: its row, sealed body and
    /// search rows. Returns `false` when it was not cached.
    pub fn drop_stale_message(
        &mut self,
        account_id: &str,
        folder: &str,
        uid: u32,
    ) -> rusqlite::Result<bool> {
        Ok(self.remove_messages(account_id, folder, &[uid])? > 0)
    }

    /// After a page read: drops the cached messages with a UID in
    /// `low..=high`, the range the server answered for, that are not in
    /// `present`. Messages outside the range are not touched.
    pub fn prune_expunged(
        &mut self,
        account_id: &str,
        folder: &str,
        low: u32,
        high: u32,
        present: &[u32],
    ) -> rusqlite::Result<usize> {
        let cached: Vec<u32> = self
            .conn
            .prepare_cached(
                "SELECT uid FROM mail_messages
                 WHERE account_id = ?1 AND folder = ?2 AND uid BETWEEN ?3 AND ?4",
            )?
            .query_map(params![account_id, folder, low, high], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let present: std::collections::HashSet<u32> = present.iter().copied().collect();
        let gone: Vec<u32> = cached
            .into_iter()
            .filter(|uid| !present.contains(uid))
            .collect();
        if gone.is_empty() {
            return Ok(0);
        }
        self.remove_messages(account_id, folder, &gone)
    }

    /// Caches a sealed body, then evicts the least recently cached bodies until
    /// the total fits [`MAX_CACHED_BODY_BYTES`]. Returns `false` when `sealed`
    /// is outside `29..=MAX_SEALED_BODY_BYTES` or the header row is not cached.
    pub fn store_sealed_body(
        &mut self,
        account_id: &str,
        folder: &str,
        uid: u32,
        sealed: &[u8],
        now: i64,
    ) -> rusqlite::Result<bool> {
        let bytes = sealed.len();
        if !(29..=MAX_SEALED_BODY_BYTES).contains(&bytes) {
            return Ok(false);
        }
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "UPDATE mail_messages SET body_sealed = ?4, body_bytes = ?5, body_cached_at = ?6
             WHERE account_id = ?1 AND folder = ?2 AND uid = ?3",
            params![account_id, folder, uid, sealed, bytes as i64, now],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        loop {
            let total: i64 = tx.query_row(
                "SELECT coalesce(sum(body_bytes), 0) FROM mail_messages",
                [],
                |r| r.get(0),
            )?;
            if total <= MAX_CACHED_BODY_BYTES {
                break;
            }
            let evicted = tx.execute(
                "UPDATE mail_messages SET body_sealed = NULL, body_bytes = 0, body_cached_at = NULL
                 WHERE (account_id, folder, uid) = (
                     SELECT account_id, folder, uid FROM mail_messages WHERE body_bytes > 0
                     ORDER BY body_cached_at, account_id, folder, uid LIMIT 1)",
                [],
            )?;
            if evicted == 0 {
                break;
            }
        }
        tx.commit()?;
        Ok(true)
    }

    /// Indexes the words of a decrypted message for local search (T-712),
    /// replacing what was indexed for it before. The caller indexes only
    /// while the person has switched this on. Returns `false` when the
    /// message's header row is not cached (nothing to find it by).
    pub fn index_decrypted_body(
        &mut self,
        account_id: &str,
        folder: &str,
        uid: u32,
        text: &str,
    ) -> rusqlite::Result<bool> {
        let mut end = text.len().min(MAX_DECRYPTED_INDEX_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let tx = self.conn.transaction()?;
        let rowid: Option<i64> = tx
            .query_row(
                "SELECT map.rowid FROM mail_search_map map
                 JOIN mail_messages m
                   ON m.account_id = map.account_id AND m.folder = map.folder AND m.uid = map.uid
                 WHERE map.account_id = ?1 AND map.folder = ?2 AND map.uid = ?3",
                params![account_id, folder, uid],
                |r| r.get(0),
            )
            .optional()?;
        let Some(rowid) = rowid else {
            return Ok(false);
        };
        tx.execute("DELETE FROM mail_body_search WHERE rowid = ?1", [rowid])?;
        tx.execute(
            "INSERT INTO mail_body_search(rowid, body) VALUES (?1, ?2)",
            params![rowid, &text[..end]],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Forgets every decrypted message's words (T-712), when the person
    /// switches decrypted search off or clears stored mail.
    pub fn clear_decrypted_index(&mut self) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO mail_body_search(mail_body_search) VALUES('delete-all')",
            [],
        )?;
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        Ok(())
    }

    /// How many messages have decrypted words indexed.
    pub fn decrypted_index_count(&self) -> rusqlite::Result<i64> {
        self.conn
            .query_row("SELECT count(*) FROM mail_body_search", [], |r| r.get(0))
    }

    /// The cached sealed body of a message, if any.
    pub fn cached_sealed_body(
        &self,
        account_id: &str,
        folder: &str,
        uid: u32,
    ) -> rusqlite::Result<Option<Vec<u8>>> {
        let row: Option<(Option<Vec<u8>>, i64)> = self
            .conn
            .query_row(
                "SELECT body_sealed, body_bytes
                 FROM mail_messages WHERE account_id = ?1 AND folder = ?2 AND uid = ?3",
                params![account_id, folder, uid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(row.and_then(|(sealed, bytes)| if bytes > 0 { sealed } else { None }))
    }

    /// Deletes every cached message across all accounts and folders, then
    /// checkpoints the WAL.
    pub fn clear_messages(&mut self) -> rusqlite::Result<usize> {
        let tx = self.conn.transaction()?;
        let deleted = tx.execute("DELETE FROM mail_messages", [])?;
        tx.execute("DELETE FROM mail_search_map", [])?;
        tx.execute(
            "INSERT INTO mail_search(mail_search) VALUES('delete-all')",
            [],
        )?;
        tx.commit()?;
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        Ok(deleted)
    }

    /// Searches cached mail headers (subject, sender, recipients) locally using
    /// the FTS5 index. Returns at most `limit.min(200)` hits, newest first.
    pub fn search_cached(
        &self,
        account: Option<&str>,
        folder: Option<&str>,
        query: &str,
        limit: usize,
    ) -> rusqlite::Result<Vec<MailSearchHit>> {
        let capped = limit.min(MAX_SEARCH_RESULTS);
        if capped == 0 {
            return Ok(Vec::new());
        }
        let Some(fts_query) = sanitise_fts_query(query) else {
            return Ok(Vec::new());
        };
        let sql = format!(
            "SELECT m.account_id, m.folder, {MESSAGE_COLUMNS_ALIASED}
             FROM mail_search s
             JOIN mail_search_map map ON map.rowid = s.rowid
             JOIN mail_messages m
               ON m.account_id = map.account_id
              AND m.folder = map.folder
              AND m.uid = map.uid
             WHERE mail_search MATCH ?1
               AND (?2 IS NULL OR m.account_id = ?2)
               AND (?3 IS NULL OR m.folder = ?3)
             ORDER BY m.date DESC, m.uid DESC
             LIMIT ?4"
        );
        self.conn
            .prepare_cached(&sql)?
            .query_map(params![fts_query, account, folder, capped as i64], |row| {
                Ok(MailSearchHit {
                    account_id: row.get(0)?,
                    folder: row.get(1)?,
                    message: MailMessageRecord {
                        uid: row.get(2)?,
                        message_id: row.get(3)?,
                        subject: row.get(4)?,
                        from_json: row.get(5)?,
                        to_json: row.get(6)?,
                        cc_json: row.get(7)?,
                        date: row.get(8)?,
                        flags: row.get(9)?,
                        size: row.get(10)?,
                        has_attachments: row.get(11)?,
                        snippet: row.get(12)?,
                        in_reply_to: row.get(13)?,
                        references_json: row.get(14)?,
                    },
                })
            })?
            .collect()
    }

    /// Searches saved mail with operators (T-700): words through the FTS
    /// index (per column for `from:`, `to:` and `subject:`), attachments and
    /// dates on the message rows. A filter with no words reads the rows
    /// directly. Newest first, at most [`MAX_SEARCH_RESULTS`].
    pub fn search_cached_filtered(
        &self,
        account: Option<&str>,
        folder: Option<&str>,
        filter: &MailSearchFilter,
        limit: usize,
    ) -> rusqlite::Result<Vec<MailSearchHit>> {
        let capped = limit.min(MAX_SEARCH_RESULTS);
        let no_row_filters =
            !filter.has_attachment && filter.before.is_none() && filter.after.is_none();
        let fts = filter_fts_query(filter);
        let body_fts = body_fts_query(filter);
        if capped == 0 || (fts.is_none() && no_row_filters) {
            return Ok(Vec::new());
        }
        let checks = "(?2 IS NULL OR m.account_id = ?2)
               AND (?3 IS NULL OR m.folder = ?3)
               AND (?5 = 0 OR m.has_attachments = 1)
               AND (?6 IS NULL OR m.date < ?6)
               AND (?7 IS NULL OR m.date >= ?7)";
        let sql = if fts.is_some() {
            // Words match the headers, or the words of decrypted mail that
            // were indexed (T-712; empty unless the person switched it on).
            format!(
                "SELECT m.account_id, m.folder, {MESSAGE_COLUMNS_ALIASED}
                 FROM mail_search_map map
                 JOIN mail_messages m
                   ON m.account_id = map.account_id
                  AND m.folder = map.folder
                  AND m.uid = map.uid
                 WHERE (map.rowid IN (SELECT rowid FROM mail_search WHERE mail_search MATCH ?1)
                        OR (?8 IS NOT NULL AND map.rowid IN
                            (SELECT rowid FROM mail_body_search WHERE mail_body_search MATCH ?8)))
                   AND {checks}
                 ORDER BY m.date DESC, m.uid DESC
                 LIMIT ?4"
            )
        } else {
            format!(
                "SELECT m.account_id, m.folder, {MESSAGE_COLUMNS_ALIASED}
                 FROM mail_messages m
                 WHERE ?1 IS NULL AND (?8 IS NULL OR 1) AND {checks}
                 ORDER BY m.date DESC, m.uid DESC
                 LIMIT ?4"
            )
        };
        self.conn
            .prepare_cached(&sql)?
            .query_map(
                params![
                    fts,
                    account,
                    folder,
                    capped as i64,
                    i64::from(filter.has_attachment),
                    filter.before,
                    filter.after,
                    body_fts
                ],
                |row| {
                    Ok(MailSearchHit {
                        account_id: row.get(0)?,
                        folder: row.get(1)?,
                        message: MailMessageRecord {
                            uid: row.get(2)?,
                            message_id: row.get(3)?,
                            subject: row.get(4)?,
                            from_json: row.get(5)?,
                            to_json: row.get(6)?,
                            cc_json: row.get(7)?,
                            date: row.get(8)?,
                            flags: row.get(9)?,
                            size: row.get(10)?,
                            has_attachments: row.get(11)?,
                            snippet: row.get(12)?,
                            in_reply_to: row.get(13)?,
                            references_json: row.get(14)?,
                        },
                    })
                },
            )?
            .collect()
    }

    /// Total bytes of cached bodies.
    pub fn cached_body_bytes(&self) -> rusqlite::Result<i64> {
        self.conn.query_row(
            "SELECT coalesce(sum(body_bytes), 0) FROM mail_messages",
            [],
            |r| r.get(0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fork_migrations, migrations};

    fn meta() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        migrations::apply(&mut conn, fork_migrations::FORK_META).unwrap();
        conn
    }

    fn account(id: &str) -> MailAccountRecord {
        MailAccountRecord {
            id: id.into(),
            display_name: "Ann".into(),
            email: "ann@example.com".into(),
            imap_host: "imap.example.com".into(),
            imap_port: 993,
            imap_security: "tls".into(),
            smtp_host: "smtp.example.com".into(),
            smtp_port: 587,
            smtp_security: "starttls".into(),
            username: "ann".into(),
            colour: "#336699".into(),
            signature: "-- Ann".into(),
            save_sent_copy: true,
        }
    }

    fn folder(path: &str, validity: u32) -> MailFolderRecord {
        MailFolderRecord {
            path: path.into(),
            name: path.into(),
            delimiter: Some("/".into()),
            role: if path == "INBOX" { "inbox" } else { "other" }.into(),
            unread: 2,
            total: 9,
            uid_validity: Some(validity),
            uid_next: Some(10),
            highest_modseq: Some(77),
            selectable: true,
        }
    }

    fn message(uid: u32) -> MailMessageRecord {
        MailMessageRecord {
            uid,
            message_id: Some(format!("m{uid}@x")),
            subject: format!("Subject {uid}"),
            from_json: r#"[{"name":"Ann","email":"ann@example.com"}]"#.into(),
            to_json: "[]".into(),
            cc_json: "[]".into(),
            date: Some(1_731_499_200),
            flags: 1,
            size: 1234,
            has_attachments: false,
            snippet: "hello".into(),
            in_reply_to: None,
            references_json: "[]".into(),
        }
    }

    #[test]
    fn the_migration_creates_the_mail_tables_and_roundtrips_accounts() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        assert!(cache.accounts().unwrap().is_empty());
        assert!(cache.save_account(&account("a1")).unwrap());
        assert!(cache.save_account(&account("a2")).unwrap());
        let mut changed = account("a1");
        changed.signature = "new".into();
        changed.save_sent_copy = false;
        assert!(cache.save_account(&changed).unwrap());
        let accounts = cache.accounts().unwrap();
        assert_eq!(
            accounts.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["a1", "a2"]
        );
        assert_eq!(accounts[0], changed);
        assert_eq!(
            cache.account("a2").unwrap().unwrap().smtp_security,
            "starttls"
        );
        assert!(cache.account("zz").unwrap().is_none());
    }

    fn sent_message(uid: u32, to: &str, date: i64) -> MailMessageRecord {
        MailMessageRecord {
            to_json: to.into(),
            from_json: r#"[{"name":"Ann","email":"ann@example.com"}]"#.into(),
            date: Some(date),
            ..message(uid)
        }
    }

    fn received(uid: u32, from: &str, date: i64) -> MailMessageRecord {
        MailMessageRecord {
            from_json: from.into(),
            date: Some(date),
            ..message(uid)
        }
    }

    fn contact_cache(conn: &mut Connection) {
        let mut cache = MailCache::new(conn);
        cache.save_account(&account("a1")).unwrap();
        let mut sent = folder("Sent", 1);
        sent.role = "sent".into();
        let mut junk = folder("Junk", 1);
        junk.role = "junk".into();
        cache
            .replace_folders("a1", &[folder("INBOX", 1), sent, junk])
            .unwrap();
    }

    const NOW: i64 = 1_731_499_200;
    const DAY: i64 = 86_400;

    #[test]
    fn contacts_rank_by_frequency_and_recency_and_match_names_and_addresses() {
        let mut conn = meta();
        contact_cache(&mut conn);
        let mut cache = MailCache::new(&mut conn);
        cache
            .store_headers(
                "a1",
                "Sent",
                Some(1),
                &[
                    sent_message(
                        1,
                        r#"[{"name":"Bob Brown","email":"bob@example.com"}]"#,
                        NOW - DAY,
                    ),
                    sent_message(
                        2,
                        r#"[{"name":"Bob Brown","email":"bob@example.com"}]"#,
                        NOW - 2 * DAY,
                    ),
                    sent_message(
                        3,
                        r#"[{"name":null,"email":"bea@example.com"}]"#,
                        NOW - 3 * DAY,
                    ),
                ],
            )
            .unwrap();
        cache
            .store_headers(
                "a1",
                "INBOX",
                Some(1),
                &[
                    received(
                        1,
                        r#"[{"name":"Bea Old","email":"bea@example.com"}]"#,
                        NOW - 400 * DAY,
                    ),
                    received(
                        2,
                        r#"[{"name":"Bernd","email":"bernd@example.com"}]"#,
                        NOW - 10 * DAY,
                    ),
                    received(
                        3,
                        r#"[{"name":"Carl","email":"carl@example.com"}]"#,
                        NOW - DAY,
                    ),
                    received(
                        4,
                        r#"[{"name":"Bob Brown","email":"BOB@example.com"}]"#,
                        NOW - 5 * DAY,
                    ),
                ],
            )
            .unwrap();
        let found = cache.contacts_at("b", 10, NOW).unwrap();
        let emails: Vec<&str> = found.iter().map(|c| c.email.as_str()).collect();
        // Bob: two sent + one received (case-folded together); Bea: sent + old; Bernd: one received.
        assert_eq!(
            emails,
            ["bob@example.com", "bea@example.com", "bernd@example.com"]
        );
        assert_eq!(found[0].count, 3);
        assert_eq!(found[0].name.as_deref(), Some("Bob Brown"));
        assert_eq!(found[0].last, NOW - DAY);
        // A word of the name matches too, and Bea keeps the name from the newest row that had one.
        let found = cache.contacts_at("old", 10, NOW).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name.as_deref(), Some("Bea Old"));
        // Prefix on the address.
        assert_eq!(
            cache.contacts_at("CARL@", 10, NOW).unwrap()[0].email,
            "carl@example.com"
        );
        // Substrings inside a word do not match.
        assert!(cache.contacts_at("rown", 10, NOW).unwrap().is_empty());
    }

    #[test]
    fn contacts_are_bounded_and_skip_junk_own_addresses_and_bad_input() {
        let mut conn = meta();
        contact_cache(&mut conn);
        let mut cache = MailCache::new(&mut conn);
        let many: Vec<MailMessageRecord> = (1..=30)
            .map(|uid| {
                received(
                    uid,
                    &format!(r#"[{{"name":"P {uid}","email":"p{uid}@example.com"}}]"#),
                    NOW - i64::from(uid) * DAY,
                )
            })
            .collect();
        cache.store_headers("a1", "INBOX", Some(1), &many).unwrap();
        cache
            .store_headers(
                "a1",
                "Junk",
                Some(1),
                &[received(
                    1,
                    r#"[{"name":"P Spam","email":"pspam@example.com"}]"#,
                    NOW,
                )],
            )
            .unwrap();
        cache
            .store_headers(
                "a1",
                "Sent",
                Some(1),
                &[sent_message(
                    1,
                    r#"[{"name":"Me","email":"ann@example.com"}]"#,
                    NOW,
                )],
            )
            .unwrap();
        let found = cache.contacts_at("p", 1_000, NOW).unwrap();
        assert_eq!(found.len(), MAX_CONTACT_RESULTS as usize);
        assert_eq!(found[0].email, "p1@example.com");
        assert!(found.iter().all(|c| c.email != "pspam@example.com"));
        assert_eq!(cache.contacts_at("p", 3, NOW).unwrap().len(), 3);
        assert_eq!(cache.contacts_at("p", 0, NOW).unwrap().len(), 1);
        // Own address, empty, control and oversized prefixes, SQL wildcards.
        assert!(cache.contacts_at("ann@", 10, NOW).unwrap().is_empty());
        assert!(cache.contacts_at("  ", 10, NOW).unwrap().is_empty());
        assert!(cache.contacts_at("p\n", 10, NOW).unwrap().len() <= 20);
        assert!(cache.contacts_at("p\u{0}x", 10, NOW).unwrap().is_empty());
        assert!(cache
            .contacts_at(&"p".repeat(MAX_CONTACT_PREFIX_BYTES + 1), 10, NOW)
            .unwrap()
            .is_empty());
        assert!(cache.contacts_at("%", 10, NOW).unwrap().is_empty());
        assert!(cache.contacts_at("_", 10, NOW).unwrap().is_empty());
    }

    #[test]
    fn contacts_survive_malformed_stored_json_and_hostile_addresses() {
        let mut conn = meta();
        contact_cache(&mut conn);
        let mut cache = MailCache::new(&mut conn);
        cache
            .store_headers(
                "a1",
                "INBOX",
                Some(1),
                &[
                    received(1, r#"{"not":"a list"}"#, NOW),
                    received(2, r#"[{"name":"X","email":"x y@example.com"}]"#, NOW),
                    received(3, r#"[{"name":"X","email":"x\u0007@example.com"}]"#, NOW),
                    received(
                        4,
                        r#"[{"name":"Xavier","email":"xavier@example.com"}]"#,
                        NOW,
                    ),
                ],
            )
            .unwrap();
        let found = cache.contacts_at("x", 10, NOW).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].email, "xavier@example.com");
    }

    #[test]
    fn the_schema_holds_no_password_column() {
        let conn = meta();
        for table in ["mail_accounts", "mail_folders", "mail_messages"] {
            let columns: Vec<String> = conn
                .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            assert!(
                !columns
                    .iter()
                    .any(|c| c.contains("pass") || c.contains("secret") || c.contains("token")),
                "{table}: {columns:?}"
            );
        }
    }

    #[test]
    fn the_account_limit_and_check_constraints_refuse_bad_rows() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        for n in 0..MAX_MAIL_ACCOUNTS {
            assert!(cache.save_account(&account(&format!("a{n}"))).unwrap());
        }
        assert!(!cache.save_account(&account("one-too-many")).unwrap());
        assert!(
            cache.save_account(&account("a0")).unwrap(),
            "replacing is not adding"
        );
        assert!(cache.remove_account("a1").unwrap());
        assert!(cache.save_account(&account("../evil")).is_err());
        let mut bad = account("ok");
        bad.imap_security = "plain".into();
        assert!(
            cache.save_account(&bad).is_err(),
            "plain text is not storable"
        );
    }

    #[test]
    fn folders_replace_in_place_and_a_validity_change_drops_cached_messages() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache
            .replace_folders("a1", &[folder("INBOX", 7), folder("Old", 1)])
            .unwrap();
        cache
            .store_headers("a1", "INBOX", Some(7), &[message(1), message(2)])
            .unwrap();
        cache
            .store_headers("a1", "Old", Some(1), &[message(1)])
            .unwrap();
        assert_eq!(
            cache.cached_headers("a1", "INBOX", None, 10).unwrap().len(),
            2
        );
        // Same validity keeps messages; "Old" disappears with its messages.
        cache.replace_folders("a1", &[folder("INBOX", 7)]).unwrap();
        assert_eq!(cache.folders("a1").unwrap().len(), 1);
        assert_eq!(
            cache.cached_headers("a1", "INBOX", None, 10).unwrap().len(),
            2
        );
        assert!(cache
            .cached_headers("a1", "Old", None, 10)
            .unwrap()
            .is_empty());
        // A new UIDVALIDITY invalidates every cached UID.
        cache.replace_folders("a1", &[folder("INBOX", 8)]).unwrap();
        assert!(cache
            .cached_headers("a1", "INBOX", None, 10)
            .unwrap()
            .is_empty());
        let stored = &cache.folders("a1").unwrap()[0];
        assert_eq!(
            (stored.uid_validity, stored.highest_modseq, stored.unread),
            (Some(8), Some(77), 2)
        );
    }

    #[test]
    fn headers_page_flag_and_remove() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.replace_folders("a1", &[folder("INBOX", 7)]).unwrap();
        let rows: Vec<_> = (1..=5).map(message).collect();
        cache.store_headers("a1", "INBOX", Some(7), &rows).unwrap();
        let page = cache.cached_headers("a1", "INBOX", Some(4), 2).unwrap();
        assert_eq!(page.iter().map(|m| m.uid).collect::<Vec<_>>(), [3, 2]);
        assert_eq!(
            page[0],
            MailMessageRecord {
                snippet: String::new(),
                ..rows[2].clone()
            }
        );
        assert!(cache.set_flags("a1", "INBOX", 3, 3).unwrap());
        assert_eq!(
            cache.cached_headers("a1", "INBOX", Some(4), 1).unwrap()[0].flags,
            3
        );
        assert!(!cache.set_flags("a1", "INBOX", 99, 1).unwrap());
        assert_eq!(
            cache
                .update_flag_bit("a1", "INBOX", &[3, 4, 99], 2, true)
                .unwrap(),
            2
        );
        assert_eq!(
            cache.cached_headers("a1", "INBOX", Some(4), 1).unwrap()[0].flags,
            3
        );
        assert_eq!(
            cache
                .update_flag_bit("a1", "INBOX", &[3], 1, false)
                .unwrap(),
            1
        );
        assert_eq!(
            cache.cached_headers("a1", "INBOX", Some(4), 1).unwrap()[0].flags,
            2
        );
        assert_eq!(
            cache.remove_messages("a1", "INBOX", &[1, 2, 77]).unwrap(),
            2
        );
        assert_eq!(
            cache.cached_headers("a1", "INBOX", None, 10).unwrap().len(),
            3
        );
        // A hostile header cannot exceed its column bound.
        let mut huge = message(9);
        huge.subject = "x".repeat(2000);
        assert!(cache
            .store_headers("a1", "INBOX", Some(7), &[huge])
            .is_err());
        let mut bad_json = message(10);
        bad_json.from_json = "not json".into();
        assert!(cache
            .store_headers("a1", "INBOX", Some(7), &[bad_json])
            .is_err());
    }

    #[test]
    fn bodies_cache_on_demand_survive_header_refresh_and_evict_oldest_first() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.replace_folders("a1", &[folder("INBOX", 7)]).unwrap();
        cache
            .store_headers("a1", "INBOX", Some(7), &[message(1), message(2)])
            .unwrap();
        let body = vec![1u8; 64];
        assert!(cache
            .store_sealed_body("a1", "INBOX", 1, &body, 100)
            .unwrap());
        assert_eq!(
            cache.cached_sealed_body("a1", "INBOX", 1).unwrap(),
            Some(body.clone())
        );
        assert_eq!(cache.cached_sealed_body("a1", "INBOX", 2).unwrap(), None);
        cache
            .store_headers("a1", "INBOX", Some(7), &[message(1)])
            .unwrap();
        assert_eq!(
            cache.cached_sealed_body("a1", "INBOX", 1).unwrap(),
            Some(body.clone()),
            "refresh keeps the body"
        );
        assert!(
            !cache
                .store_sealed_body("a1", "INBOX", 99, &body, 100)
                .unwrap(),
            "no header row, no body"
        );
        assert_eq!(cache.cached_body_bytes().unwrap(), 64);
    }

    #[test]
    fn the_body_budget_evicts_the_least_recently_cached() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.replace_folders("a1", &[folder("INBOX", 7)]).unwrap();
        let rows: Vec<_> = (1..=70).map(message).collect();
        cache.store_headers("a1", "INBOX", Some(7), &rows).unwrap();
        let chunk = vec![1u8; 4 * 1024 * 1024];
        for uid in 1..=70u32 {
            assert!(cache
                .store_sealed_body("a1", "INBOX", uid, &chunk, i64::from(uid))
                .unwrap());
        }
        assert!(cache.cached_body_bytes().unwrap() <= MAX_CACHED_BODY_BYTES);
        assert_eq!(
            cache.cached_sealed_body("a1", "INBOX", 1).unwrap(),
            None,
            "oldest evicted"
        );
        assert!(
            cache
                .cached_sealed_body("a1", "INBOX", 70)
                .unwrap()
                .is_some(),
            "newest kept"
        );
        assert_eq!(
            cache
                .cached_headers("a1", "INBOX", None, 200)
                .unwrap()
                .len(),
            70,
            "headers stay"
        );
    }

    #[test]
    fn clearing_removes_every_cached_message_and_keeps_accounts_and_folders() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.replace_folders("a1", &[folder("INBOX", 7)]).unwrap();
        cache
            .store_headers("a1", "INBOX", Some(7), &[message(1), message(2)])
            .unwrap();
        assert!(cache
            .store_sealed_body("a1", "INBOX", 1, &[2u8; 48], 100)
            .unwrap());
        assert_eq!(cache.clear_messages().unwrap(), 2);
        assert!(cache
            .cached_headers("a1", "INBOX", None, 10)
            .unwrap()
            .is_empty());
        assert_eq!(cache.cached_body_bytes().unwrap(), 0);
        assert_eq!(cache.accounts().unwrap().len(), 1);
        assert_eq!(cache.folders("a1").unwrap().len(), 1);
    }

    #[test]
    fn a_snippet_is_never_stored() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.replace_folders("a1", &[folder("INBOX", 7)]).unwrap();
        let mut row = message(1);
        row.snippet = "hello".into();
        cache.store_headers("a1", "INBOX", Some(7), &[row]).unwrap();
        let stored = cache.cached_headers("a1", "INBOX", None, 10).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].snippet, "");
    }

    #[test]
    fn sealed_bodies_out_of_bounds_are_refused() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.replace_folders("a1", &[folder("INBOX", 7)]).unwrap();
        cache
            .store_headers("a1", "INBOX", Some(7), &[message(1)])
            .unwrap();
        assert!(!cache
            .store_sealed_body("a1", "INBOX", 1, &[1u8; 28], 100)
            .unwrap());
        assert!(!cache
            .store_sealed_body("a1", "INBOX", 1, &vec![1u8; MAX_SEALED_BODY_BYTES + 1], 100)
            .unwrap());
        assert_eq!(cache.cached_body_bytes().unwrap(), 0);
    }

    #[test]
    fn removing_an_account_removes_everything_cached_for_it() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.save_account(&account("a2")).unwrap();
        for id in ["a1", "a2"] {
            cache.replace_folders(id, &[folder("INBOX", 7)]).unwrap();
            cache
                .store_headers(id, "INBOX", Some(7), &[message(1)])
                .unwrap();
        }
        assert!(cache.remove_account("a1").unwrap());
        assert!(!cache.remove_account("a1").unwrap());
        assert!(cache.folders("a1").unwrap().is_empty());
        assert!(cache
            .cached_headers("a1", "INBOX", None, 10)
            .unwrap()
            .is_empty());
        assert_eq!(
            cache.cached_headers("a2", "INBOX", None, 10).unwrap().len(),
            1
        );
    }

    #[test]
    fn the_new_migration_is_forward_only_and_validates_its_manifest() {
        let mut conn = meta();
        let latest = fork_migrations::FORK_META.last().unwrap().version;
        assert!(latest >= 4);
        // Re-applying is a no-op and the schema still matches its version.
        migrations::apply(&mut conn, fork_migrations::FORK_META).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, latest);
        migrations::validate_current(&conn, fork_migrations::FORK_META).unwrap();
    }

    fn search_map_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT count(*) FROM mail_search_map", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn search_cached_finds_by_subject_sender_and_diacritics() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.replace_folders("a1", &[folder("INBOX", 7)]).unwrap();
        let mut msg = message(1);
        msg.subject = "Café Résumé Meeting".into();
        msg.from_json = r#"[{"name":"Jürgen Müller","email":"juergen@example.com"}]"#.into();
        msg.to_json = r#"[{"name":"Zoë","email":"zoe@example.com"}]"#.into();
        cache.store_headers("a1", "INBOX", Some(7), &[msg]).unwrap();

        let by_subject = cache.search_cached(None, None, "cafe resume", 10).unwrap();
        assert_eq!(by_subject.len(), 1);
        assert_eq!(by_subject[0].message.uid, 1);

        let by_sender = cache
            .search_cached(Some("a1"), Some("INBOX"), "jurgen", 10)
            .unwrap();
        assert_eq!(by_sender.len(), 1);

        let by_recipient = cache.search_cached(Some("a1"), None, "zoe", 10).unwrap();
        assert_eq!(by_recipient.len(), 1);

        let wrong_folder = cache
            .search_cached(Some("a1"), Some("Sent"), "cafe", 10)
            .unwrap();
        assert!(wrong_folder.is_empty());
    }

    #[test]
    fn decrypted_words_are_found_only_while_indexed_and_go_with_their_message() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.replace_folders("a1", &[folder("INBOX", 9)]).unwrap();
        let mut secret = message(1);
        secret.subject = "Encrypted message".into();
        cache
            .store_headers("a1", "INBOX", Some(9), &[secret, message(2)])
            .unwrap();
        let find = |cache: &MailCache<'_>, words: &[&str]| -> Vec<u32> {
            let filter = MailSearchFilter {
                text: words.iter().map(|w| (*w).to_owned()).collect(),
                ..Default::default()
            };
            cache
                .search_cached_filtered(Some("a1"), None, &filter, 10)
                .unwrap()
                .into_iter()
                .map(|hit| hit.message.uid)
                .collect()
        };
        assert!(find(&cache, &["doorcode"]).is_empty());
        assert!(cache
            .index_decrypted_body("a1", "INBOX", 1, "The doorcode is 4711")
            .unwrap());
        assert!(
            !cache
                .index_decrypted_body("a1", "INBOX", 99, "no such message")
                .unwrap(),
            "a message without a cached header is not indexed"
        );
        assert_eq!(find(&cache, &["doorcode"]), [1]);
        assert_eq!(find(&cache, &["doorcode", "4711"]), [1]);
        // Header words still match as before.
        assert_eq!(find(&cache, &["encrypted"]), [1]);
        // Column operators never reach the body index.
        let by_subject = MailSearchFilter {
            subject: vec!["doorcode".into()],
            ..Default::default()
        };
        assert!(cache
            .search_cached_filtered(None, None, &by_subject, 10)
            .unwrap()
            .is_empty());
        // Indexing again replaces the words.
        cache
            .index_decrypted_body("a1", "INBOX", 1, "nothing left")
            .unwrap();
        assert!(find(&cache, &["doorcode"]).is_empty());
        assert_eq!(cache.decrypted_index_count().unwrap(), 1);
        // The words leave with the message.
        cache.remove_messages("a1", "INBOX", &[1]).unwrap();
        assert_eq!(cache.decrypted_index_count().unwrap(), 0);
        cache
            .index_decrypted_body("a1", "INBOX", 2, "again words")
            .unwrap();
        cache.clear_decrypted_index().unwrap();
        assert!(find(&cache, &["again"]).is_empty());
    }

    #[test]
    fn filtered_search_reads_columns_attachments_and_dates() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache
            .replace_folders("a1", &[folder("INBOX", 9), folder("Sent", 9)])
            .unwrap();
        let mut first = message(1);
        first.subject = "Quarterly report".into();
        first.from_json = r#"[{"name":"Ann","email":"ann@example.com"}]"#.into();
        first.to_json = r#"[{"name":"Bob","email":"bob@example.com"}]"#.into();
        first.date = Some(1_704_067_200); // 2024-01-01
        first.has_attachments = true;
        let mut second = message(2);
        second.subject = "Lunch with Ann".into();
        second.from_json = r#"[{"name":"Bob","email":"bob@example.com"}]"#.into();
        second.to_json = r#"[{"name":"Ann","email":"ann@example.com"}]"#.into();
        second.date = Some(1_709_251_200); // 2024-03-01
        second.has_attachments = false;
        cache
            .store_headers("a1", "INBOX", Some(9), &[first])
            .unwrap();
        cache
            .store_headers("a1", "Sent", Some(9), &[second])
            .unwrap();
        let find = |filter: MailSearchFilter| -> Vec<u32> {
            cache
                .search_cached_filtered(None, None, &filter, 10)
                .unwrap()
                .into_iter()
                .map(|hit| hit.message.uid)
                .collect()
        };
        let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            find(MailSearchFilter {
                text: words(&["ann"]),
                ..Default::default()
            }),
            [2, 1]
        );
        assert_eq!(
            find(MailSearchFilter {
                from: words(&["ann"]),
                ..Default::default()
            }),
            [1]
        );
        assert_eq!(
            find(MailSearchFilter {
                to: words(&["ann"]),
                ..Default::default()
            }),
            [2]
        );
        assert_eq!(
            find(MailSearchFilter {
                subject: words(&["lunch"]),
                ..Default::default()
            }),
            [2]
        );
        assert_eq!(
            find(MailSearchFilter {
                has_attachment: true,
                ..Default::default()
            }),
            [1]
        );
        assert_eq!(
            find(MailSearchFilter {
                after: Some(1_706_745_600),
                ..Default::default()
            }),
            [2],
            "after 2024-02-01"
        );
        assert_eq!(
            find(MailSearchFilter {
                text: words(&["ann"]),
                before: Some(1_706_745_600),
                ..Default::default()
            }),
            [1]
        );
        assert!(
            find(MailSearchFilter::default()).is_empty(),
            "an empty filter finds nothing"
        );
        assert!(find(MailSearchFilter {
            text: words(&["\"\""]),
            ..Default::default()
        })
        .is_empty());
    }

    #[test]
    fn search_cached_removes_hits_on_delete_uidvalidity_drop_remove_account_and_clear() {
        let mut conn = meta();
        {
            let mut cache = MailCache::new(&mut conn);
            cache.save_account(&account("a1")).unwrap();
            cache.save_account(&account("a2")).unwrap();
            cache
                .replace_folders("a1", &[folder("INBOX", 7), folder("Archive", 3)])
                .unwrap();
            cache.replace_folders("a2", &[folder("INBOX", 1)]).unwrap();

            let mut m1 = message(1);
            m1.subject = "AlphaToken".into();
            let mut m2 = message(2);
            m2.subject = "BetaToken".into();
            cache
                .store_headers("a1", "INBOX", Some(7), &[m1, m2])
                .unwrap();

            let mut m3 = message(3);
            m3.subject = "GammaToken".into();
            cache
                .store_headers("a1", "Archive", Some(3), &[m3])
                .unwrap();

            let mut m4 = message(4);
            m4.subject = "DeltaToken".into();
            cache.store_headers("a2", "INBOX", Some(1), &[m4]).unwrap();

            // Delete single uid
            cache.remove_messages("a1", "INBOX", &[1]).unwrap();
            assert!(cache
                .search_cached(None, None, "AlphaToken", 10)
                .unwrap()
                .is_empty());
            assert_eq!(
                cache
                    .search_cached(None, None, "BetaToken", 10)
                    .unwrap()
                    .len(),
                1
            );

            // UIDVALIDITY reset clears the folder's index
            cache.store_headers("a1", "INBOX", Some(8), &[]).unwrap();
            assert!(cache
                .search_cached(None, None, "BetaToken", 10)
                .unwrap()
                .is_empty());

            // Dropping a folder clears its index
            cache.replace_folders("a1", &[folder("INBOX", 8)]).unwrap();
            assert!(cache
                .search_cached(None, None, "GammaToken", 10)
                .unwrap()
                .is_empty());

            // Removing account clears its index
            cache.remove_account("a2").unwrap();
            assert!(cache
                .search_cached(None, None, "DeltaToken", 10)
                .unwrap()
                .is_empty());
        }
        assert_eq!(search_map_count(&conn), 0);

        // clear_messages leaves zero hits and zero rows in mail_search_map
        {
            let mut cache = MailCache::new(&mut conn);
            let mut m5 = message(5);
            m5.subject = "EpsilonToken".into();
            cache.store_headers("a1", "INBOX", Some(8), &[m5]).unwrap();
            assert_eq!(
                cache
                    .search_cached(None, None, "EpsilonToken", 10)
                    .unwrap()
                    .len(),
                1
            );
            cache.clear_messages().unwrap();
            assert!(cache
                .search_cached(None, None, "EpsilonToken", 10)
                .unwrap()
                .is_empty());
        }
        assert_eq!(search_map_count(&conn), 0);
    }

    #[test]
    fn a_stale_message_leaves_with_its_search_hits_and_nothing_else() {
        let mut conn = meta();
        {
            let mut cache = MailCache::new(&mut conn);
            cache.save_account(&account("a1")).unwrap();
            cache
                .replace_folders("a1", &[folder("INBOX", 7), folder("Archive", 3)])
                .unwrap();
            let rows: Vec<MailMessageRecord> = (1..=5)
                .map(|uid| {
                    let mut row = message(uid);
                    row.subject = format!("Token{uid}");
                    row
                })
                .collect();
            cache.store_headers("a1", "INBOX", Some(7), &rows).unwrap();
            cache
                .store_headers("a1", "Archive", Some(3), &rows[..1])
                .unwrap();
            let hits = |cache: &MailCache<'_>, word: &str| {
                cache.search_cached(None, None, word, 10).unwrap().len()
            };

            assert!(cache.drop_stale_message("a1", "INBOX", 1).unwrap());
            assert!(!cache.drop_stale_message("a1", "INBOX", 1).unwrap());
            // The same uid in another folder stays.
            assert_eq!(hits(&cache, "Token1"), 1);

            // The server answered for 2..=4 and still has only 3.
            assert_eq!(cache.prune_expunged("a1", "INBOX", 2, 4, &[3]).unwrap(), 2);
            assert_eq!(hits(&cache, "Token2"), 0);
            assert_eq!(hits(&cache, "Token3"), 1);
            assert_eq!(hits(&cache, "Token4"), 0);
            assert_eq!(hits(&cache, "Token5"), 1);
        }
        assert_eq!(search_map_count(&conn), 3);
    }

    #[test]
    fn search_cached_handles_hostile_queries_and_caps_results() {
        let mut conn = meta();
        let mut cache = MailCache::new(&mut conn);
        cache.save_account(&account("a1")).unwrap();
        cache.replace_folders("a1", &[folder("INBOX", 7)]).unwrap();
        let rows: Vec<MailMessageRecord> = (1..=250)
            .map(|uid| {
                let mut m = message(uid);
                m.subject = format!("CommonWord {uid}");
                m
            })
            .collect();
        cache.store_headers("a1", "INBOX", Some(7), &rows).unwrap();

        let huge = "a ".repeat(5_000);
        for hostile in [
            "",
            "   ",
            "\"\"\"",
            "\"unterminated",
            "NEAR/3",
            "*",
            "a OR b NOT c",
            "subject:foo",
            huge.as_str(),
        ] {
            let res = cache.search_cached(None, None, hostile, 50).unwrap();
            assert!(res.len() <= 50, "query {hostile:?} exceeded limit");
        }

        let capped = cache.search_cached(None, None, "CommonWord", 500).unwrap();
        assert_eq!(capped.len(), MAX_SEARCH_RESULTS);
    }

    #[test]
    fn search_index_leaves_no_plaintext_body_or_deleted_subject_on_disk() {
        const BODY_MARKER: &str = "T413BODYSECRET";
        const CLEAR_SUBJECT: &str = "T413CLEARSUBJECT";
        const REMOVE_SUBJECT: &str = "T413REMOVESUBJECT";
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("fork.sqlite");
        {
            let mut conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA secure_delete=ON;")
                .unwrap();
            migrations::apply(&mut conn, fork_migrations::FORK_META).unwrap();
            let mut cache = MailCache::new(&mut conn);
            cache.save_account(&account("a1")).unwrap();
            cache.save_account(&account("a2")).unwrap();
            cache.replace_folders("a1", &[folder("INBOX", 1)]).unwrap();
            cache.replace_folders("a2", &[folder("INBOX", 1)]).unwrap();

            let mut m1 = message(1);
            m1.subject = CLEAR_SUBJECT.into();
            m1.snippet = BODY_MARKER.into();
            cache.store_headers("a1", "INBOX", Some(1), &[m1]).unwrap();

            let mut m2 = message(2);
            m2.subject = REMOVE_SUBJECT.into();
            m2.snippet = BODY_MARKER.into();
            cache.store_headers("a2", "INBOX", Some(1), &[m2]).unwrap();

            cache.remove_account("a2").unwrap();
            cache.clear_messages().unwrap();
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .unwrap();
        }
        let main_bytes = std::fs::read(&db_path).unwrap();
        let wal_path = dir.path().join("fork.sqlite-wal");
        let wal_bytes = if wal_path.exists() {
            std::fs::read(&wal_path).unwrap()
        } else {
            Vec::new()
        };
        for marker in [BODY_MARKER, CLEAR_SUBJECT, REMOVE_SUBJECT] {
            let needle = marker.as_bytes();
            assert!(
                !main_bytes.windows(needle.len()).any(|w| w == needle),
                "marker {marker} remained in fork.sqlite"
            );
            assert!(
                !wal_bytes.windows(needle.len()).any(|w| w == needle),
                "marker {marker} remained in fork.sqlite-wal"
            );
        }
    }
}
