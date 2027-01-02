//! The mail engine: one reusable IMAP connection per account with bounded
//! timeouts and a single reconnect, SMTP submission with an optional copy
//! into Sent, and a separate IDLE connection for `watch_inbox`. Opening a
//! message and searching each have their own connection too, so neither a
//! slow body nor a slow server search holds up the list (T-777).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::{Mutex as AsyncMutex, Notify};

use zephium_oauth::manager::AccessTokenSource;
use zephium_oauth::provider::Purpose;

use crate::auth::{AuthKind, Credential};
use crate::crypto::keys::{self as crypto_keys, KeyPlan};
use crate::crypto::{self, Crypto, CryptoProblem, Protection};
use crate::error::{MailError, Result};
use crate::imap::{ImapSession, ListRead, PreviewRead, Timings};
use crate::limits::{MAX_ACCOUNTS, MAX_FOLDERS, MAX_PAGE};
use crate::mime;
use crate::model::{
    Account, AttachmentInfo, Draft, FlagKind, Folder, FolderCounts, FolderRole, HeaderPage,
    MessageBody, MessageHeader, WatchOutcome,
};
use crate::row_memory::{KnownRow, RowMemory};
use crate::smtp::{compose, SmtpSender};
use crate::transport::Connector;
use crate::vault::PasswordVault;

impl MailError {
    /// True when the connection itself is suspect and a fresh one may help.
    #[must_use]
    pub fn is_connection(self) -> bool {
        matches!(self, Self::Offline | Self::Timeout | Self::Protocol)
    }
}

/// How long a cached connection may sit unused before [`MailEngine::keep_alive`]
/// sends it a NOOP: servers close idle sessions (T-406).
pub const KEEP_ALIVE_IDLE: Duration = Duration::from_secs(4 * 60);

/// One account's cached connection, and when it was last used.
#[derive(Default)]
struct Cached {
    session: Option<ImapSession>,
    used: Option<Instant>,
}

type Slot = Arc<AsyncMutex<Cached>>;

/// How long a list or message read waits its turn on the account's
/// connection before it answers [`MailError::Busy`] (T-777). A wait in
/// Zephium's own queue is "busy", never a server timeout that would read as
/// offline.
pub const QUEUE_WAIT: Duration = Duration::from_secs(15);

/// The longest one folder's server search may work, connecting included
/// (T-777). The frame waits a little longer, so it always hears the answer.
pub const SEARCH_DEADLINE: Duration = Duration::from_secs(75);

/// How long an unused search connection stays open before
/// [`MailEngine::keep_alive`] logs it out (T-777).
pub const SEARCH_IDLE: Duration = Duration::from_secs(60);

/// One account's search connection (T-777). Searches run here, one at a
/// time, never on the connection the list, flags and moves share.
#[derive(Default)]
struct SearchSlot {
    cached: AsyncMutex<Cached>,
    /// Woken by [`MailEngine::stop_search`]: a running or waiting search ends.
    stop: Notify,
}

/// Result of sending: the message went out; `saved_copy` says whether the
/// copy in Sent was also stored.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SendOutcome {
    /// True when the Sent copy was appended.
    pub saved_copy: bool,
}

/// What deleting a folder takes with it, for the confirmation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DeleteImpact {
    /// Messages in the folder and in every folder below it.
    pub messages: u32,
    /// Folders below it, at any depth.
    pub subfolders: u32,
}

/// What testing an account's two servers found. `None` means it worked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AccountTest {
    /// Incoming server.
    pub imap: Option<MailError>,
    /// Outgoing server.
    pub smtp: Option<MailError>,
}

/// The engine. Cheap to share behind an `Arc`.
pub struct MailEngine {
    connector: Arc<dyn Connector>,
    vault: Arc<dyn PasswordVault>,
    smtp: Arc<dyn SmtpSender>,
    tokens: Option<Arc<dyn AccessTokenSource>>,
    slots: Mutex<HashMap<String, Slot>>,
    /// Dedicated interactive connection for `message()` so body loads never
    /// queue behind folder syncs or background label counting.
    read_slots: Mutex<HashMap<String, Slot>>,
    /// At most one search connection per account (T-777).
    search_slots: Mutex<HashMap<String, Arc<SearchSlot>>>,
    /// OpenPGP and S/MIME (T-712); without tools every protected message
    /// reads as it came, marked as such.
    crypto: Arc<dyn Crypto>,
    /// OpenPGP keys the person accepted for encryption in Zephium.
    accepted_keys: Mutex<HashSet<String>>,
    /// Recently opened protected messages, newest last: their attachments
    /// are read from the opened content, not the server's structure.
    protected: Mutex<VecDeque<(String, String, u32)>>,
    /// List rows already read, so a folder read again asks only for what is
    /// new (T-1206). In memory only: rows carry previews.
    rows: Mutex<RowMemory>,
}

/// Messages whose previews [`MailEngine::fill_previews`] reads in one turn on
/// the connection, so opening another folder waits for a few at most.
pub const PREVIEW_CHUNK: usize = 10;

/// What [`MailEngine::fill_previews`] did.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PreviewFill {
    /// Rows completed.
    pub rows: u32,
    /// Rows among them that have a preview text to show.
    pub with_text: u32,
    /// Bytes the server sent.
    pub bytes: u64,
    /// Why it ended early, if it failed.
    pub failed: Option<MailError>,
}

/// Most protected messages remembered for attachment reads.
const MAX_PROTECTED_REMEMBERED: usize = 256;

impl From<CryptoProblem> for MailError {
    fn from(problem: CryptoProblem) -> Self {
        match problem {
            CryptoProblem::NoTool => Self::CryptoUnavailable,
            CryptoProblem::NotFound | CryptoProblem::NoSecretKey => Self::MissingKey,
            CryptoProblem::TooLarge => Self::TooLarge,
            CryptoProblem::Timeout => Self::Timeout,
            _ => Self::CryptoFailed,
        }
    }
}

impl std::fmt::Debug for MailEngine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("MailEngine").finish_non_exhaustive()
    }
}

macro_rules! with_slot {
    (wait $wait:expr, $pool:expr, $engine:expr, $account:expr, |$session:ident| $operation:expr) => {{
        let slot = MailEngine::slot_from($pool, &$account.id)?;
        let mut cached = MailEngine::lock_within(&slot, $wait).await?;
        cached.used = Some(Instant::now());
        let mut retried = false;
        loop {
            if cached.session.is_none() {
                cached.session = Some($engine.connect($account).await?);
            }
            let $session = cached.session.as_mut().ok_or(MailError::Internal)?;
            let outcome = $operation.await;
            // A server that sent more than a command allows leaves the stream
            // out of step: never reuse that connection, whatever the outcome.
            if cached
                .session
                .as_ref()
                .is_some_and(ImapSession::is_poisoned)
            {
                cached.session = None;
            }
            match outcome {
                Ok(value) => break Ok(value),
                Err(error) if error.is_connection() => {
                    cached.session = None;
                    if retried {
                        break Err(error);
                    }
                    retried = true;
                }
                Err(error) => break Err(error),
            }
        }
    }};
    ($pool:expr, $engine:expr, $account:expr, |$session:ident| $operation:expr) => {
        with_slot!(wait None, $pool, $engine, $account, |$session| $operation)
    };
}

macro_rules! with_session {
    ($engine:expr, $account:expr, |$session:ident| $operation:expr) => {{
        with_slot!(&$engine.slots, $engine, $account, |$session| $operation)
    }};
}

/// Folders [`MailEngine::label_counts`] counts in one turn on the connection.
pub const LABEL_COUNT_CHUNK: usize = 10;

/// The longest name of one folder level, in characters.
pub const MAX_FOLDER_LEAF_CHARS: usize = 255;

/// The most of a message's source [`MailEngine::raw_source`] returns, in bytes.
pub const MAX_SOURCE_BYTES: usize = 512 * 1024;

/// A message's text for "View source": invalid UTF-8 replaced, cut at
/// [`MAX_SOURCE_BYTES`]; the flag says whether it was cut.
fn source_text(raw: &[u8]) -> (String, bool) {
    let end = raw.len().min(MAX_SOURCE_BYTES);
    (
        String::from_utf8_lossy(&raw[..end]).into_owned(),
        raw.len() > MAX_SOURCE_BYTES,
    )
}

/// The delimiter used when the server announced none.
const DEFAULT_DELIMITER: char = '/';

/// A folder level the person typed: trimmed, 1 to 255 characters, no control
/// characters and no delimiter (that would make it two levels).
fn leaf_name(name: &str, delimiter: char) -> Result<&str> {
    let leaf = name.trim();
    let count = leaf.chars().count();
    if count == 0
        || count > MAX_FOLDER_LEAF_CHARS
        || leaf.chars().any(char::is_control)
        || leaf.contains(delimiter)
    {
        return Err(MailError::InvalidInput);
    }
    Ok(leaf)
}

/// `path` is `ancestor` itself or lies below it.
fn within(path: &str, ancestor: &str, delimiter: char) -> bool {
    path.strip_prefix(ancestor)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(delimiter))
}

/// INBOX and the special-use folders are never renamed, moved or deleted.
fn protected(folder: &Folder) -> bool {
    folder.role != FolderRole::Other || folder.path.eq_ignore_ascii_case("INBOX")
}

fn delimiter_near(folders: &[Folder], near: Option<&Folder>) -> char {
    near.and_then(|folder| folder.delimiter)
        .or_else(|| folders.iter().find_map(|folder| folder.delimiter))
        .unwrap_or(DEFAULT_DELIMITER)
}

fn find<'a>(folders: &'a [Folder], path: &str) -> Result<&'a Folder> {
    folders
        .iter()
        .find(|folder| folder.path == path)
        .ok_or(MailError::NotFound)
}

/// The UIDs of `rows` (newest first) that carry `ids`, one for each time an id
/// is named, and the ids with too few rows, as often as they are named.
fn match_moved(rows: &[MessageHeader], ids: &[String]) -> (Vec<u32>, Vec<String>) {
    let mut by_id: HashMap<String, Vec<u32>> = HashMap::new();
    for row in rows {
        let id = row.message_id.as_deref();
        if let Some(id) = id.and_then(crate::snooze::clean_message_id) {
            by_id.entry(id).or_default().push(row.uid);
        }
    }
    let mut wanted: HashMap<&str, usize> = HashMap::new();
    for id in ids {
        *wanted.entry(id).or_default() += 1;
    }
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for id in ids {
        // Taken at the first mention, so a repeated id is matched once.
        let Some(count) = wanted.remove(id.as_str()) else {
            continue;
        };
        match by_id.get(id) {
            Some(uids) if uids.len() >= count => found.extend(uids.iter().take(count)),
            _ => missing.extend(std::iter::repeat_n(id.clone(), count)),
        }
    }
    (found, missing)
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

impl MailEngine {
    /// Builds an engine over its three ports.
    #[must_use]
    pub fn new(
        connector: Arc<dyn Connector>,
        vault: Arc<dyn PasswordVault>,
        smtp: Arc<dyn SmtpSender>,
    ) -> Self {
        Self {
            connector,
            vault,
            smtp,
            tokens: None,
            slots: Mutex::new(HashMap::new()),
            read_slots: Mutex::new(HashMap::new()),
            search_slots: Mutex::new(HashMap::new()),
            crypto: Arc::new(crypto::gnupg::GnuPg::default()),
            accepted_keys: Mutex::new(HashSet::new()),
            protected: Mutex::new(VecDeque::new()),
            rows: Mutex::new(RowMemory::default()),
        }
    }

    /// Adds the source of OAuth access tokens. Without one, OAuth accounts
    /// fail with [`MailError::Credentials`] and password accounts work as before.
    #[must_use]
    pub fn with_tokens(mut self, tokens: Arc<dyn AccessTokenSource>) -> Self {
        self.tokens = Some(tokens);
        self
    }

    /// Uses this OpenPGP/S/MIME backend (T-712).
    #[must_use]
    pub fn with_crypto(mut self, crypto: Arc<dyn Crypto>) -> Self {
        self.crypto = crypto;
        self
    }

    /// The OpenPGP/S/MIME backend.
    #[must_use]
    pub fn crypto(&self) -> Arc<dyn Crypto> {
        Arc::clone(&self.crypto)
    }

    /// Replaces the OpenPGP keys the person accepted for encryption.
    pub fn set_accepted_keys(&self, fingerprints: HashSet<String>) {
        *self
            .accepted_keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = fingerprints;
    }

    fn remember_protected(&self, account: &str, folder: &str, uid: u32) {
        let mut seen = self
            .protected
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let key = (account.to_owned(), folder.to_owned(), uid);
        seen.retain(|entry| entry != &key);
        seen.push_back(key);
        while seen.len() > MAX_PROTECTED_REMEMBERED {
            seen.pop_front();
        }
    }

    fn is_protected(&self, account: &str, folder: &str, uid: u32) -> bool {
        self.protected
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|(a, f, u)| a == account && f == folder && *u == uid)
    }

    /// Opens a protected raw message on a blocking thread: decrypted or
    /// checked, or as it came with the reason. `None` when not protected.
    async fn open_protected(&self, raw: Vec<u8>) -> Result<Option<crypto::mime::Opened>> {
        let crypto = Arc::clone(&self.crypto);
        tokio::task::spawn_blocking(move || crypto::mime::open(crypto.as_ref(), &raw))
            .await
            .map_err(|_| MailError::Internal)
    }

    /// Which keys sending `draft` with `protection` would use, and which are
    /// missing. Lists the keyring on a blocking thread.
    pub async fn key_plan(
        &self,
        account: &Account,
        draft: &Draft,
        protection: Protection,
    ) -> Result<KeyPlan> {
        let crypto = Arc::clone(&self.crypto);
        if !crypto.available(protection.protocol) {
            return Err(MailError::CryptoUnavailable);
        }
        let accepted = self
            .accepted_keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let lower = |list: &[crate::model::Address]| -> Vec<String> {
            list.iter()
                .map(|address| address.email.trim().to_lowercase())
                .collect()
        };
        let own = vec![account.email.trim().to_lowercase()];
        let visible: Vec<String> = lower(&draft.to)
            .into_iter()
            .chain(lower(&draft.cc))
            .collect();
        let hidden = lower(&draft.bcc);
        tokio::task::spawn_blocking(move || {
            let public = if protection.encrypt {
                crypto.keys(protection.protocol, false)?
            } else {
                Vec::new()
            };
            let secret = crypto.keys(protection.protocol, true)?;
            Ok::<_, CryptoProblem>(crypto_keys::plan(
                protection, &public, &secret, &own, &visible, &hidden, &accepted,
            ))
        })
        .await
        .map_err(|_| MailError::Internal)?
        .map_err(MailError::from)
    }

    /// The composed message, signed or encrypted as the draft asks.
    async fn protected_raw(
        &self,
        account: &Account,
        draft: &Draft,
        raw: Vec<u8>,
    ) -> Result<Vec<u8>> {
        let Some(protection) = draft.protection.filter(|protection| !protection.is_none()) else {
            return Ok(raw);
        };
        let plan = self.key_plan(account, draft, protection).await?;
        if !plan.complete() {
            return Err(MailError::MissingKey);
        }
        let crypto = Arc::clone(&self.crypto);
        tokio::task::spawn_blocking(move || {
            crypto::mime::protect(crypto.as_ref(), &raw, protection, &plan)
        })
        .await
        .map_err(|_| MailError::Internal)?
        .map_err(MailError::from)
    }

    /// The draft as the Drafts folder may hold it (T-751). A draft set to
    /// encrypt never reaches the server readable: it is encrypted to the
    /// sender's own key only, unsigned, so only the sender can open it again;
    /// without such a key it is refused ([`MailError::MissingKey`]) rather
    /// than stored in the clear. A draft that is only signed is stored as it
    /// is: signing a text that will still change proves nothing.
    async fn draft_raw(&self, account: &Account, draft: &Draft, raw: Vec<u8>) -> Result<Vec<u8>> {
        let Some(asked) = draft.protection.filter(|protection| protection.encrypt) else {
            return Ok(raw);
        };
        let protection = Protection {
            protocol: asked.protocol,
            sign: false,
            encrypt: true,
        };
        let own_only = Draft {
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            ..Draft::default()
        };
        let plan = self.key_plan(account, &own_only, protection).await?;
        if !plan.complete() {
            return Err(MailError::MissingKey);
        }
        let crypto = Arc::clone(&self.crypto);
        tokio::task::spawn_blocking(move || {
            crypto::mime::protect(crypto.as_ref(), &raw, protection, &plan)
        })
        .await
        .map_err(|_| MailError::Internal)?
        .map_err(MailError::from)
    }

    /// What to present to the account's servers right now: its password, or
    /// a bearer token that is refreshed first when it is about to expire.
    async fn credential(&self, account: &Account) -> Result<Credential> {
        match &account.auth {
            AuthKind::Password => Ok(Credential::Password(self.vault.get(&account.id)?)),
            kind @ AuthKind::Oauth { .. } => {
                let config = kind.oauth_config().ok_or(MailError::Internal)?;
                let tokens = self.tokens.as_ref().ok_or(MailError::Credentials)?;
                let token = tokens
                    .access_token(&account.id, &config, Purpose::Mail)
                    .await?;
                Ok(Credential::Bearer(token))
            }
        }
    }

    fn slot_from(pool: &Mutex<HashMap<String, Slot>>, account_id: &str) -> Result<Slot> {
        let mut slots = pool.lock().unwrap_or_else(PoisonError::into_inner);
        if !slots.contains_key(account_id) && slots.len() >= MAX_ACCOUNTS {
            return Err(MailError::Busy);
        }
        Ok(slots.entry(account_id.to_owned()).or_default().clone())
    }

    /// Locks a connection slot, waiting at most `wait` when given: a longer
    /// wait in our own queue is [`MailError::Busy`] (T-777).
    async fn lock_within(
        slot: &Slot,
        wait: Option<Duration>,
    ) -> Result<tokio::sync::MutexGuard<'_, Cached>> {
        match wait {
            None => Ok(slot.lock().await),
            Some(wait) => tokio::time::timeout(wait, slot.lock())
                .await
                .map_err(|_| MailError::Busy),
        }
    }

    fn search_slot(&self, account_id: &str) -> Result<Arc<SearchSlot>> {
        let mut slots = self
            .search_slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !slots.contains_key(account_id) && slots.len() >= MAX_ACCOUNTS {
            return Err(MailError::Busy);
        }
        Ok(Arc::clone(slots.entry(account_id.to_owned()).or_default()))
    }

    async fn connect(&self, account: &Account) -> Result<ImapSession> {
        account.validate()?;
        let credential = self.credential(account).await?;
        let first = self.sign_in(account, &credential).await;
        let (Err(MailError::AuthFailed), Credential::Bearer(refused)) = (&first, &credential)
        else {
            return first;
        };
        // A token may be withdrawn before its time is up. A new one tells that
        // from a sign-in that is really over (T-1259).
        if let Some(tokens) = &self.tokens {
            tokens.refused(&account.id).await;
        }
        let renewed = self.credential(account).await?;
        if matches!(&renewed, Credential::Bearer(token) if token == refused) {
            return first;
        }
        self.sign_in(account, &renewed).await
    }

    async fn sign_in(&self, account: &Account, credential: &Credential) -> Result<ImapSession> {
        ImapSession::connect(
            &*self.connector,
            &account.imap,
            &account.username,
            credential,
        )
        .await
    }

    /// Drops the account's cached connection (after removal or a password change).
    pub async fn forget(&self, account_id: &str) {
        self.row_memory().forget(account_id);
        self.stop_search(account_id).await;
        self.search_slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(account_id);
        for pool in [&self.slots, &self.read_slots] {
            let slot = pool
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(account_id);
            if let Some(slot) = slot {
                if let Some(session) = slot.lock().await.session.take() {
                    session.logout().await;
                }
            }
        }
    }

    /// Sends a NOOP on the account's cached connection once it has been idle
    /// for [`KEEP_ALIVE_IDLE`], so the server keeps the session open (T-406).
    /// Never waits for a connection in use. A connection that fails the NOOP
    /// is dropped, so the next command connects again. A search connection
    /// unused for [`SEARCH_IDLE`] is logged out instead (T-777). Returns
    /// whether a NOOP was sent.
    pub async fn keep_alive(&self, account_id: &str) -> bool {
        self.keep_alive_at(account_id, Instant::now()).await
    }

    /// [`MailEngine::keep_alive`] at the given instant, so the idle time can be
    /// tested.
    pub async fn keep_alive_at(&self, account_id: &str, now: Instant) -> bool {
        self.release_idle_search(account_id, now).await;
        let mut sent = false;
        for pool in [&self.slots, &self.read_slots] {
            let slot = pool
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(account_id)
                .cloned();
            let Some(slot) = slot else {
                continue;
            };
            let Ok(mut cached) = slot.try_lock() else {
                continue;
            };
            let idle = cached
                .used
                .is_some_and(|used| now.saturating_duration_since(used) > KEEP_ALIVE_IDLE);
            if !idle {
                continue;
            }
            let Some(session) = cached.session.as_mut() else {
                continue;
            };
            let alive = session.noop().await.is_ok();
            if alive {
                cached.used = Some(now);
            } else {
                cached.session = None;
            }
            if cached
                .session
                .as_ref()
                .is_some_and(ImapSession::is_poisoned)
            {
                cached.session = None;
            }
            sent = true;
        }
        sent
    }

    /// Logs out the account's search connection once it has been unused for
    /// [`SEARCH_IDLE`]; one in use is never waited for.
    async fn release_idle_search(&self, account_id: &str, now: Instant) {
        let slot = self
            .search_slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(account_id)
            .cloned();
        let Some(slot) = slot else {
            return;
        };
        let idle = {
            let Ok(mut cached) = slot.cached.try_lock() else {
                return;
            };
            let unused = cached
                .used
                .is_none_or(|used| now.saturating_duration_since(used) > SEARCH_IDLE);
            if unused {
                cached.session.take()
            } else {
                None
            }
        };
        if let Some(session) = idle {
            session.logout().await;
        }
    }

    /// Tests both servers with a password that is not stored yet.
    pub async fn test_account(&self, account: &Account, password: &str) -> Result<AccountTest> {
        self.test_credential(account, &Credential::password(password))
            .await
    }

    /// Tests both servers with a credential that is not stored yet (a
    /// password, or the access token of a sign-in not yet attached to an
    /// account).
    pub async fn test_credential(
        &self,
        account: &Account,
        credential: &Credential,
    ) -> Result<AccountTest> {
        account.validate()?;
        let imap = match ImapSession::connect(
            &*self.connector,
            &account.imap,
            &account.username,
            credential,
        )
        .await
        {
            Ok(session) => {
                session.logout().await;
                None
            }
            Err(error) => Some(error),
        };
        let smtp = self
            .smtp
            .check(&account.smtp, &account.username, credential)
            .await
            .err();
        Ok(AccountTest { imap, smtp })
    }

    /// Folders with roles and unread counts. This is also the refresh used by sync.
    pub async fn folders(&self, account: &Account) -> Result<Vec<Folder>> {
        with_session!(self, account, |session| session.list_folders(true))
    }

    /// The counts of folders [`Self::folders`] listed with `counts_known`
    /// false (T-403). They are read [`LABEL_COUNT_CHUNK`] at a time, each
    /// chunk a separate turn on the connection, so other commands are not held
    /// up behind a long run. A folder removed meanwhile is left out.
    pub async fn label_counts(
        &self,
        account: &Account,
        paths: &[String],
    ) -> Result<Vec<FolderCounts>> {
        if paths.len() > MAX_FOLDERS {
            return Err(MailError::InvalidInput);
        }
        let mut out = Vec::with_capacity(paths.len());
        for chunk in paths.chunks(LABEL_COUNT_CHUNK) {
            let mut counted = with_session!(self, account, |session| session.folder_counts(chunk))?;
            out.append(&mut counted);
        }
        Ok(out)
    }

    fn row_memory(&self) -> std::sync::MutexGuard<'_, RowMemory> {
        self.rows.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Forgets every remembered list row, previews included.
    pub fn forget_rows(&self) {
        self.row_memory().clear();
    }

    /// The previews remembered for a folder, by UID. Never asks the server.
    #[must_use]
    pub fn known_snippets(&self, account_id: &str, folder: &str) -> HashMap<u32, String> {
        let known = self.row_memory().get(account_id, folder);
        known
            .iter()
            .flat_map(|known| &known.rows)
            .filter(|(_, row)| row.previewed && !row.header.snippet.is_empty())
            .map(|(uid, row)| (*uid, row.header.snippet.clone()))
            .collect()
    }

    /// One page for the message list (T-1206): rows already known only have
    /// their flags read again. On the first page new rows come without their
    /// preview and are named in `bare`, for [`Self::fill_previews`]; older
    /// pages come complete.
    pub async fn list_page(
        &self,
        account: &Account,
        folder: &str,
        before_uid: Option<u32>,
        limit: u32,
    ) -> Result<(ListRead, Timings)> {
        let known = self.row_memory().get(&account.id, folder);
        let known = known.as_deref();
        let previews = before_uid.is_some();
        // A list read waits its turn only so long: then it is busy (T-777).
        let (read, timings) = with_slot!(wait Some(QUEUE_WAIT), &self.slots, self, account, |session| async move {
            let read = session
                .list_page(folder, before_uid, limit, known, previews)
                .await?;
            Ok::<_, MailError>((read, session.last_timings()))
        })?;
        if let Some(validity) = read.page.uid_validity {
            let bare: HashSet<u32> = read.bare.iter().copied().collect();
            let listed: HashSet<u32> = read.page.messages.iter().map(|header| header.uid).collect();
            let low = read.page.next_before.unwrap_or(1);
            let high = before_uid.map_or(u32::MAX, |uid| uid.saturating_sub(1));
            let rows = read.page.messages.iter().map(|header| KnownRow {
                header: header.clone(),
                previewed: !bare.contains(&header.uid),
            });
            let mut memory = self.row_memory();
            memory.forget_gone(&account.id, folder, validity, low, high, &listed);
            memory.store(&account.id, folder, validity, rows);
        }
        Ok((read, timings))
    }

    /// One turn of [`Self::fill_previews`].
    async fn preview_turn(
        &self,
        account: &Account,
        folder: &str,
        uid_validity: u32,
        uids: &[u32],
    ) -> Result<PreviewRead> {
        with_slot!(wait Some(QUEUE_WAIT), &self.slots, self, account, |session| {
            session.preview_rows(folder, uid_validity, uids)
        })
    }

    /// Reads the previews of `uids` and remembers them, [`PREVIEW_CHUNK`] at a
    /// time, each chunk a separate turn on the connection. `admit` is asked
    /// before every turn; false ends the work. What was read stays known when
    /// a later turn fails.
    pub async fn fill_previews(
        &self,
        account: &Account,
        folder: &str,
        uid_validity: u32,
        uids: &[u32],
        admit: impl Fn() -> bool,
    ) -> PreviewFill {
        let mut fill = PreviewFill::default();
        for chunk in uids.chunks(PREVIEW_CHUNK) {
            if !admit() {
                break;
            }
            let turn = self
                .preview_turn(account, folder, uid_validity, chunk)
                .await;
            let read = match turn {
                Ok(read) => read,
                Err(error) => {
                    fill.failed = Some(error);
                    break;
                }
            };
            fill.bytes = fill.bytes.saturating_add(read.bytes);
            for row in &read.rows {
                fill.rows += 1;
                fill.with_text += u32::from(!row.snippet.is_empty());
            }
            let rows = read.rows.into_iter().map(|header| KnownRow {
                header,
                previewed: true,
            });
            self.row_memory()
                .store(&account.id, folder, uid_validity, rows);
        }
        fill
    }

    /// One page of message headers, newest first, along with per-phase timings.
    pub async fn headers_timed(
        &self,
        account: &Account,
        folder: &str,
        before_uid: Option<u32>,
        limit: u32,
    ) -> Result<(HeaderPage, Timings)> {
        // A list read waits its turn only so long: then it is busy (T-777).
        with_slot!(wait Some(QUEUE_WAIT), &self.slots, self, account, |session| async move {
            let page = session.headers(folder, before_uid, limit).await?;
            Ok::<_, MailError>((page, session.last_timings()))
        })
    }

    /// One page of message headers, newest first.
    pub async fn headers(
        &self,
        account: &Account,
        folder: &str,
        before_uid: Option<u32>,
        limit: u32,
    ) -> Result<HeaderPage> {
        self.headers_timed(account, folder, before_uid, limit)
            .await
            .map(|(page, _)| page)
    }

    /// One message with its body.
    pub async fn message(&self, account: &Account, folder: &str, uid: u32) -> Result<MessageBody> {
        let body = with_slot!(
            wait Some(QUEUE_WAIT),
            &self.read_slots,
            self,
            account,
            |session| session.fetch_message(folder, uid)
        )?;
        if !crypto::mime::looks_protected(&body) {
            return Ok(body);
        }
        // Signed or encrypted (T-712): read it whole and open it.
        let raw = with_slot!(
            wait Some(QUEUE_WAIT),
            &self.read_slots,
            self,
            account,
            |session| session.fetch_raw(folder, uid)
        )?;
        let Some(opened) = self.open_protected(raw).await? else {
            return Ok(body);
        };
        self.remember_protected(&account.id, folder, uid);
        let mut shown = opened.body;
        // The list row's facts (UID, flags) stay those the server gave.
        shown.header = MessageHeader {
            has_attachments: shown.attachments.iter().any(|a| !a.inline),
            ..body.header
        };
        Ok(shown)
    }

    /// One attachment's bytes.
    pub async fn attachment(
        &self,
        account: &Account,
        folder: &str,
        uid: u32,
        part: u32,
    ) -> Result<(AttachmentInfo, Vec<u8>)> {
        if self.is_protected(&account.id, folder, uid) {
            // Part numbers of an opened message count inside its content.
            let raw = with_session!(self, account, |session| session.fetch_raw(folder, uid))?;
            let opened = self.open_protected(raw.clone()).await?;
            let source = opened.and_then(|opened| opened.raw).unwrap_or(raw);
            return mime::attachment_bytes(&source, part);
        }
        if let Some(found) = with_session!(self, account, |session| session
            .fetch_attachment(folder, uid, part))?
        {
            return Ok(found);
        }
        let raw = with_session!(self, account, |session| session.fetch_raw(folder, uid))?;
        mime::attachment_bytes(&raw, part)
    }

    /// Sets or clears a flag.
    pub async fn set_flag(
        &self,
        account: &Account,
        folder: &str,
        uids: &[u32],
        flag: FlagKind,
        on: bool,
    ) -> Result<()> {
        with_session!(self, account, |session| session
            .set_flag(folder, uids, flag, on))
    }

    /// Moves messages to another folder.
    pub async fn move_messages(
        &self,
        account: &Account,
        folder: &str,
        uids: &[u32],
        dest: &str,
    ) -> Result<()> {
        with_session!(self, account, |session| session
            .move_messages(folder, uids, dest))
    }

    /// The newest UIDs in `folder` of these Message-IDs (T-1346), one for each
    /// time an id is named. An id that is not there gives none.
    pub async fn newest_uids_by_message_id(
        &self,
        account: &Account,
        folder: &str,
        message_ids: &[String],
    ) -> Result<Vec<u32>> {
        with_session!(self, account, |session| async move {
            let mut found = Vec::with_capacity(message_ids.len());
            for (index, id) in message_ids.iter().enumerate() {
                if message_ids[..index].contains(id) {
                    continue;
                }
                let wanted = message_ids.iter().filter(|other| *other == id).count();
                let mut uids = session.uids_by_message_id(folder, id).await?;
                uids.sort_unstable_by(|a, b| b.cmp(a));
                found.extend(uids.into_iter().take(wanted));
            }
            Ok::<_, MailError>(found)
        })
    }

    /// The highest UID in `folder`, 0 when it is empty (T-1416). Read before a
    /// move, it tells the messages the move adds from the older ones.
    pub async fn highest_uid(&self, account: &Account, folder: &str) -> Result<u32> {
        let page = with_session!(self, account, |session| session
            .list_page(folder, None, 1, None, false))?
        .page;
        match page.messages.first() {
            Some(newest) => Ok(newest.uid),
            None if page.total == 0 => Ok(0),
            // Messages, but none near the top: the highest UID is not known.
            None => Err(MailError::NotFound),
        }
    }

    /// The UIDs in `folder` of messages just moved there (T-1416). The ones
    /// newer than `above` are read in one go and matched by Message-ID; only
    /// the ids that finds too few of are searched for one by one, and all of
    /// them when `above` is not known.
    pub async fn moved_uids(
        &self,
        account: &Account,
        folder: &str,
        above: Option<u32>,
        message_ids: &[String],
    ) -> Result<Vec<u32>> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut rows = Vec::new();
        if let Some(above) = above {
            // Some room for mail that arrives at the same time.
            let limit = u32::try_from(message_ids.len())
                .unwrap_or(MAX_PAGE)
                .saturating_add(20)
                .min(MAX_PAGE);
            if let Ok(read) = with_session!(self, account, |session| session
                .list_page(folder, None, limit, None, false))
            {
                rows = read.page.messages;
                rows.retain(|row| row.uid > above);
            }
        }
        let (mut found, missing) = match_moved(&rows, message_ids);
        if !missing.is_empty() {
            match self
                .newest_uids_by_message_id(account, folder, &missing)
                .await
            {
                Ok(more) => found.extend(more),
                Err(error) if found.is_empty() => return Err(error),
                // What was found can still be put back.
                Err(_) => {}
            }
        }
        Ok(found)
    }

    /// The folder snoozed messages wait in (T-711): one named
    /// [`crate::snooze::SNOOZED_FOLDER`] at the top level, created when missing.
    pub async fn snoozed_folder(&self, account: &Account) -> Result<String> {
        let folders = with_session!(self, account, |session| session.list_folders(false))?;
        if let Some(found) = folders.iter().find(|folder| {
            folder.selectable
                && folder
                    .path
                    .eq_ignore_ascii_case(crate::snooze::SNOOZED_FOLDER)
        }) {
            return Ok(found.path.clone());
        }
        self.create_folder(account, None, crate::snooze::SNOOZED_FOLDER)
            .await
    }

    /// Brings a snoozed message back (T-711): found in `folder` by its
    /// Message-ID, marked unread and moved to the Inbox. Returns `false` when
    /// it is no longer there (the person moved or deleted it).
    pub async fn unsnooze(
        &self,
        account: &Account,
        folder: &str,
        message_id: &str,
    ) -> Result<bool> {
        let uids = with_session!(self, account, |session| session
            .uids_by_message_id(folder, message_id))?;
        if uids.is_empty() {
            return Ok(false);
        }
        let found = &uids;
        with_session!(self, account, |session| async move {
            session
                .set_flag(folder, found, FlagKind::Seen, false)
                .await?;
            session.move_messages(folder, found, "INBOX").await
        })?;
        Ok(true)
    }

    /// Copies messages to another folder; the originals stay.
    pub async fn copy_messages(
        &self,
        account: &Account,
        folder: &str,
        uids: &[u32],
        destination: &str,
    ) -> Result<()> {
        if folder == destination {
            return Err(MailError::InvalidInput);
        }
        with_session!(self, account, |session| session.copy_messages(
            folder,
            uids,
            destination
        ))
    }

    /// The message as sent (RFC 822 text) for "View source": invalid UTF-8
    /// replaced, cut at [`MAX_SOURCE_BYTES`]; the flag is true when cut.
    pub async fn raw_source(
        &self,
        account: &Account,
        folder: &str,
        uid: u32,
    ) -> Result<(String, bool)> {
        let raw = with_session!(self, account, |session| session.fetch_raw(folder, uid))?;
        Ok(source_text(&raw))
    }

    /// One message exactly as stored on the server, for an `.eml` export.
    /// Bounded like every message fetch (`MAX_MESSAGE_BYTES`).
    pub async fn raw_message(&self, account: &Account, folder: &str, uid: u32) -> Result<Vec<u8>> {
        with_session!(self, account, |session| session.fetch_raw(folder, uid))
    }

    /// Deletes messages: into Trash, or for good when already in Trash.
    ///
    /// When the account has no recognised Trash folder nothing is removed and
    /// [`MailError::NoTrash`] comes back, unless `permanent` says the person
    /// confirmed a permanent delete.
    pub async fn delete(
        &self,
        account: &Account,
        folder: &str,
        uids: &[u32],
        permanent: bool,
    ) -> Result<()> {
        let trash = self.role_path(account, FolderRole::Trash).await?;
        match trash {
            Some(trash) if trash != folder => {
                with_session!(self, account, |session| session
                    .move_messages(folder, uids, &trash))
            }
            Some(_) => with_session!(self, account, |session| session.expunge_uids(folder, uids)),
            None if permanent => {
                with_session!(self, account, |session| session.expunge_uids(folder, uids))
            }
            None => Err(MailError::NoTrash),
        }
    }

    /// Searches subject, sender and text of one folder, on the account's own
    /// search connection (T-777): a slow server search never holds up the
    /// list, flags, moves or opening a message. Searches of one account run
    /// one at a time; each works at most [`SEARCH_DEADLINE`] and waits its
    /// turn at most [`QUEUE_WAIT`] ([`MailError::Busy`]). A search ended by
    /// [`Self::stop_search`] is [`MailError::Busy`] too.
    pub async fn search(
        &self,
        account: &Account,
        folder: &str,
        query: &str,
    ) -> Result<Vec<MessageHeader>> {
        // A query the server would never be sent is refused before any wait.
        crate::imap::search_command(query)?;
        let slot = self.search_slot(&account.id)?;
        // Made before the turn is taken: `notify_waiters` reaches it from
        // here on, waiting or working.
        let stopped = slot.stop.notified();
        tokio::pin!(stopped);
        tokio::select! {
            biased;
            () = &mut stopped => Err(MailError::Busy),
            outcome = self.search_turn(&slot, account, folder, query) => outcome,
        }
    }

    /// One search on the search connection. The connection is taken out of
    /// the slot while it works: a search cut short (stopped or past its
    /// deadline) drops it with its future, so a connection out of step is
    /// never used again.
    async fn search_turn(
        &self,
        slot: &SearchSlot,
        account: &Account,
        folder: &str,
        query: &str,
    ) -> Result<Vec<MessageHeader>> {
        let mut cached = tokio::time::timeout(QUEUE_WAIT, slot.cached.lock())
            .await
            .map_err(|_| MailError::Busy)?;
        cached.used = Some(Instant::now());
        let taken = cached.session.take();
        let worked = tokio::time::timeout(
            SEARCH_DEADLINE,
            self.search_on(taken, account, folder, query),
        )
        .await;
        cached.used = Some(Instant::now());
        let Ok((session, outcome)) = worked else {
            return Err(MailError::Timeout);
        };
        let keep = match &outcome {
            Ok(_) => true,
            Err(error) => !error.is_connection(),
        };
        if keep {
            cached.session = session.filter(|session| !session.is_poisoned());
        }
        outcome
    }

    /// Searches on `session`, or on a new connection. A kept connection the
    /// server closed meanwhile gets one fresh try; a slow server (a timeout)
    /// never does, so a search is not sent twice.
    async fn search_on(
        &self,
        session: Option<ImapSession>,
        account: &Account,
        folder: &str,
        query: &str,
    ) -> (Option<ImapSession>, Result<Vec<MessageHeader>>) {
        let reused = session.is_some();
        let mut session = match session {
            Some(session) => session,
            None => match self.connect(account).await {
                Ok(session) => session,
                Err(error) => return (None, Err(error)),
            },
        };
        match session.search(folder, query).await {
            Err(MailError::Offline | MailError::Protocol) if reused => {
                drop(session);
                match self.connect(account).await {
                    Ok(mut fresh) => {
                        let outcome = fresh.search(folder, query).await;
                        (Some(fresh), outcome)
                    }
                    Err(error) => (None, Err(error)),
                }
            }
            outcome => (Some(session), outcome),
        }
    }

    /// Stops the account's server search (T-777), when the person leaves or
    /// replaces it: the search running now and those waiting their turn end
    /// at once with [`MailError::Busy`], and the search connection is
    /// released (logged out when idle, closed with a search cut short).
    /// Searches started afterwards are not affected.
    pub async fn stop_search(&self, account_id: &str) {
        let slot = self
            .search_slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(account_id)
            .cloned();
        let Some(slot) = slot else {
            return;
        };
        slot.stop.notify_waiters();
        // A connection in use goes with the search it was cut from.
        let idle = slot
            .cached
            .try_lock()
            .ok()
            .and_then(|mut cached| cached.session.take());
        if let Some(session) = idle {
            session.logout().await;
        }
    }

    /// Creates the folder `name` at the top level or under `parent`, and
    /// returns its full path. The name is one level (see [`MAX_FOLDER_LEAF_CHARS`]);
    /// a missing parent is [`MailError::NotFound`].
    pub async fn create_folder(
        &self,
        account: &Account,
        parent: Option<&str>,
        name: &str,
    ) -> Result<String> {
        let folders = with_session!(self, account, |session| session.list_folders(false))?;
        let parent = parent.map(|path| find(&folders, path)).transpose()?;
        let delimiter = delimiter_near(&folders, parent);
        let leaf = leaf_name(name, delimiter)?;
        let path = match parent {
            Some(parent) => format!("{}{delimiter}{leaf}", parent.path),
            None => leaf.to_owned(),
        };
        let target = path.as_str();
        with_session!(self, account, |session| session.create_folder(target))?;
        Ok(path)
    }

    /// Renames the folder at `path` to `new_name` and puts it under
    /// `new_parent` (`None` is the top level; pass the current parent to only
    /// rename). Returns the new path. INBOX, special-use folders and folders
    /// holding one are refused, as is a move into the folder itself or below it.
    pub async fn rename_folder(
        &self,
        account: &Account,
        path: &str,
        new_parent: Option<&str>,
        new_name: &str,
    ) -> Result<String> {
        let folders = with_session!(self, account, |session| session.list_folders(false))?;
        let source = find(&folders, path)?;
        let delimiter = delimiter_near(&folders, Some(source));
        if folders
            .iter()
            .any(|folder| within(&folder.path, path, delimiter) && protected(folder))
        {
            return Err(MailError::InvalidInput);
        }
        let leaf = leaf_name(new_name, delimiter)?;
        let target = match new_parent {
            Some(parent) if within(parent, path, delimiter) => {
                return Err(MailError::InvalidInput);
            }
            Some(parent) => format!("{}{delimiter}{leaf}", find(&folders, parent)?.path),
            None => leaf.to_owned(),
        };
        if target == path {
            return Ok(target);
        }
        let to = target.as_str();
        with_session!(self, account, |session| session.rename_folder(path, to))?;
        Ok(target)
    }

    /// The folder at `path` and every folder below it, deepest first, once
    /// none of them is INBOX or a special-use folder.
    async fn deletable(&self, account: &Account, path: &str) -> Result<Vec<Folder>> {
        let folders = with_session!(self, account, |session| session.list_folders(false))?;
        let delimiter = delimiter_near(&folders, Some(find(&folders, path)?));
        let mut doomed: Vec<Folder> = folders
            .into_iter()
            .filter(|folder| within(&folder.path, path, delimiter))
            .collect();
        if doomed.iter().any(protected) {
            return Err(MailError::InvalidInput);
        }
        let depth = |folder: &Folder| folder.path.matches(delimiter).count();
        doomed.sort_by(|a, b| depth(b).cmp(&depth(a)).then_with(|| a.path.cmp(&b.path)));
        Ok(doomed)
    }

    /// How many messages and subfolders deleting `path` would remove.
    pub async fn delete_impact(&self, account: &Account, path: &str) -> Result<DeleteImpact> {
        let doomed = self.deletable(account, path).await?;
        let mut messages = 0u32;
        for folder in doomed.iter().filter(|folder| folder.selectable) {
            let at = folder.path.as_str();
            let count = with_session!(self, account, |session| session.message_count(at))?;
            messages = messages.saturating_add(count);
        }
        let subfolders = u32::try_from(doomed.len().saturating_sub(1)).unwrap_or(u32::MAX);
        Ok(DeleteImpact {
            messages,
            subfolders,
        })
    }

    /// Deletes a user folder with its messages. INBOX, special-use folders
    /// and folders holding one are refused before anything is sent; a folder
    /// with subfolders is deleted (deepest first) only with `with_subfolders`.
    pub async fn delete_folder(
        &self,
        account: &Account,
        path: &str,
        with_subfolders: bool,
    ) -> Result<()> {
        let doomed = self.deletable(account, path).await?;
        if doomed.len() > 1 && !with_subfolders {
            return Err(MailError::InvalidInput);
        }
        for folder in &doomed {
            let at = folder.path.as_str();
            with_session!(self, account, |session| session.delete_folder(at))?;
        }
        Ok(())
    }

    /// Marks every message of a folder read; returns how many changed.
    pub async fn mark_folder_read(&self, account: &Account, folder: &str) -> Result<u32> {
        with_session!(self, account, |session| session.mark_all_seen(folder))
    }

    /// Removes every message of the Trash or Junk folder for good and returns
    /// how many went. Only a folder the server itself marked `\Trash` or
    /// `\Junk` (SPECIAL-USE) is emptied, never one whose role was guessed from
    /// its name, and only while it still holds `expected_count` messages (the
    /// count the person confirmed); anything else is [`MailError::InvalidInput`]
    /// before a message is touched.
    pub async fn empty_folder(
        &self,
        account: &Account,
        folder: &str,
        expected_count: u32,
    ) -> Result<u32> {
        let folders = with_session!(self, account, |session| session.list_folders(false))?;
        let target = find(&folders, folder)?;
        let emptiable = matches!(target.role, FolderRole::Trash | FolderRole::Junk)
            && target.special_use
            && target.selectable;
        if !emptiable {
            return Err(MailError::InvalidInput);
        }
        let count = with_session!(self, account, |session| session.message_count(folder))?;
        if count != expected_count {
            return Err(MailError::InvalidInput);
        }
        with_session!(self, account, |session| session.empty_folder(folder))
    }

    async fn role_path(&self, account: &Account, role: FolderRole) -> Result<Option<String>> {
        let folders = with_session!(self, account, |session| session.list_folders(false))?;
        Ok(folders
            .into_iter()
            .find(|folder| folder.role == role)
            .map(|folder| folder.path))
    }

    /// Sends a message, then appends a copy to Sent when the account asks
    /// for it. A failed copy never fails a message that went out.
    pub async fn send(&self, account: &Account, draft: &Draft) -> Result<SendOutcome> {
        let mut composed = compose(account, draft, false, now())?;
        if composed.recipients.is_empty() {
            return Err(MailError::InvalidInput);
        }
        composed.raw = self
            .protected_raw(account, draft, std::mem::take(&mut composed.raw))
            .await?;
        let credential = self.credential(account).await?;
        self.smtp
            .send(&account.smtp, &account.username, &credential, &composed)
            .await?;
        let mut saved_copy = false;
        if account.save_sent_copy {
            if let Ok(Some(sent)) = self.role_path(account, FolderRole::Sent).await {
                let raw = &composed.raw;
                saved_copy = with_session!(self, account, |session| session.append(
                    &sent,
                    &["\\Seen"],
                    raw
                ))
                .is_ok();
            }
        }
        Ok(SendOutcome { saved_copy })
    }

    /// Stores the draft in the Drafts folder.
    /// Stores a draft in the Drafts folder and returns its Message-ID. With
    /// `replaces`, the earlier copy of the same draft (by its Message-ID) is
    /// removed after the new one is stored, so saving again, by hand or by
    /// auto-save, keeps one copy (T-705). Removing the old copy is best
    /// effort: the new copy is already safe when it fails.
    pub async fn save_draft(
        &self,
        account: &Account,
        draft: &Draft,
        replaces: Option<&str>,
    ) -> Result<String> {
        if replaces.is_some_and(|id| !crate::imap::draft_message_id_ok(id)) {
            return Err(MailError::InvalidInput);
        }
        let composed = compose(account, draft, true, now())?;
        let raw = self.draft_raw(account, draft, composed.raw).await?;
        let drafts = self
            .role_path(account, FolderRole::Drafts)
            .await?
            .ok_or(MailError::NotFound)?;
        let raw = &raw;
        let drafts_path = &drafts;
        with_session!(self, account, |session| async move {
            session
                .append(drafts_path, &["\\Draft", "\\Seen"], raw)
                .await?;
            if let Some(old) = replaces {
                let _ = session.delete_drafts_by_message_id(drafts_path, old).await;
            }
            Ok::<_, MailError>(())
        })?;
        Ok(composed.message_id)
    }

    /// Removes a stored draft by the Message-ID [`Self::save_draft`] returned:
    /// after the message was sent, or when the person discards it (T-705).
    pub async fn delete_draft(&self, account: &Account, message_id: &str) -> Result<()> {
        if !crate::imap::draft_message_id_ok(message_id) {
            return Err(MailError::InvalidInput);
        }
        let drafts = self
            .role_path(account, FolderRole::Drafts)
            .await?
            .ok_or(MailError::NotFound)?;
        let drafts_path = &drafts;
        with_session!(self, account, |session| async move {
            session
                .delete_drafts_by_message_id(drafts_path, message_id)
                .await
                .map(|_| ())
        })
    }

    /// Waits on IDLE for the inbox on its own connection until it changes,
    /// the renewal interval passes, or `stop` is notified.
    pub async fn watch_inbox(&self, account: &Account, stop: &Notify) -> Result<WatchOutcome> {
        self.watch_folder(account, "INBOX", stop).await
    }

    /// Waits on IDLE for any folder the account has, on its own connection
    /// (T-407): until it changes, the renewal interval passes, or `stop` is
    /// notified. A folder the server does not have is [`MailError::NotFound`].
    pub async fn watch_folder(
        &self,
        account: &Account,
        folder: &str,
        stop: &Notify,
    ) -> Result<WatchOutcome> {
        let session = self.connect(account).await?;
        let (session, outcome) = session.watch(folder, stop).await?;
        session.logout().await;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(uid: u32, id: &str) -> MessageHeader {
        MessageHeader {
            uid,
            message_id: Some(id.to_owned()),
            ..MessageHeader::default()
        }
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn moved_messages_are_matched_and_other_new_mail_is_left_out() {
        let rows = [row(13, "<new@x>"), row(12, "<b@x>"), row(11, "a@x")];
        assert_eq!(
            match_moved(&rows, &ids(&["a@x", "b@x"])),
            (vec![11, 12], Vec::new())
        );
    }

    #[test]
    fn an_id_with_too_few_rows_is_searched_for_as_often_as_it_is_named() {
        let rows = [row(13, "<b@x>"), row(12, "<a@x>"), row(11, "<a@x>")];
        let (found, missing) = match_moved(&rows, &ids(&["a@x", "b@x", "a@x", "b@x", "c@x"]));
        assert_eq!(found, [12, 11]);
        assert_eq!(missing, ["b@x", "b@x", "c@x"]);
    }

    #[test]
    fn without_rows_every_id_is_searched_for() {
        let wanted = ids(&["a@x", "b@x"]);
        assert_eq!(match_moved(&[], &wanted), (Vec::new(), wanted));
    }
}
