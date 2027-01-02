//! Fork-owned (T-0020 to T-0032): the mail commands and their one event.
//!
//! The frame projects state and submits typed intent. Passwords cross this
//! boundary once, inbound, and go straight to the OS vault; nothing here ever
//! returns, stores or logs one. Server text never reaches the frame: every
//! failure is the closed [`MailErrorV1`].
use super::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::{Notify, Semaphore};
use zephium_ipc::page_assist::{mail_refs_ok, MailRefV1, MailScopeV1};
use zephium_mail::auth::{AuthKind, Credential};
use zephium_mail::autoconfig::{self, Autoconfig, AutoconfigSource, ConfigFetcher};
use zephium_mail::cache_seal::{self, CacheKey, KeyVault, OsKeyVault};
use zephium_mail::engine::MailEngine;
use zephium_mail::limits::{MAX_ACCOUNTS, MAX_AUTOCONFIG_BYTES, MAX_PAGE};
use zephium_mail::model::{
    self as mail, Account, Address, AttachmentInfo, Draft, Endpoint, FlagKind, FolderRole,
    MessageBody, MessageHeader, OutgoingAttachment, Security, WatchOutcome,
};
use zephium_mail::remote_images::{self, FetchedImage, ImageFetcher};
use zephium_mail::rules::{self, Rule, RuleAction, RuleField};
use zephium_mail::smtp::LettreSender;
use zephium_mail::transport::TlsConnectorImpl;
use zephium_mail::vault::{OsVault, PasswordVault};
use zephium_mail::{BoxFuture, MailError};
use zephium_oauth::provider::Purpose;
use zephium_store::mail_cache::{
    CacheResult, MailAccountRecord, MailFolderRecord, MailMessageRecord,
};
use zeroize::{Zeroize, Zeroizing};

use crate::oauth::{self, OAuthProviderV1};

#[cfg(feature = "work-product")]
#[path = "mail_ask_drafts.rs"]
pub(crate) mod ask_drafts;
#[cfg(feature = "work-product")]
#[path = "mail_ask_files.rs"]
pub(crate) mod ask_files;
#[path = "mail_ask_folders.rs"]
pub(crate) mod ask_folders;
#[cfg(feature = "work-product")]
#[path = "mail_ask_later.rs"]
pub(crate) mod ask_later;
#[cfg(feature = "work-product")]
#[path = "mail_ask_people.rs"]
pub(crate) mod ask_people;
#[cfg(feature = "work-product")]
#[path = "mail_ask_rules.rs"]
pub(crate) mod ask_rules;
#[cfg(feature = "work-product")]
#[path = "mail_ask_saved.rs"]
pub(crate) mod ask_saved;
#[cfg(feature = "work-product")]
#[path = "mail_ask_search.rs"]
pub(crate) mod ask_search;
#[path = "mail_crypto.rs"]
pub(crate) mod crypto;
#[path = "mail_dkim.rs"]
pub(crate) mod dkim;
#[path = "mail_scheduled.rs"]
pub(crate) mod scheduled;
#[path = "mail_snooze.rs"]
pub(crate) mod snooze;
#[path = "mail_upload.rs"]
pub(crate) mod upload;

const EVENT: &str = "zephium:mail-changed";
const SETTING_ENABLED: &str = "mail.enabled";
/// JSON map of account id to [`AuthKind`] for OAuth accounts. Holds client
/// IDs and tenants only, never a token; absent means a password account.
const SETTING_AUTH: &str = "mail.auth";
/// JSON array of account ids in the order the person arranged them. Ids that
/// are missing from it (new accounts) follow in the order they were added;
/// ids that no longer exist are ignored.
const SETTING_ORDER: &str = "mail.account_order";
/// JSON map of account id to that account's ordered rules (T-0036). Rules see
/// only their own account's Inbox headers. Bounded by [`rules::MAX_RULES_BYTES`].
const SETTING_RULES: &str = "mail.rules";
/// Contacts saved by hand (T-703), JSON, at most 56 KiB.
const SETTING_CONTACTS: &str = "mail.contacts";
/// Searches saved as sidebar folders (T-701), JSON, at most 32 KiB.
const SETTING_SAVED_SEARCHES: &str = "mail.saved_searches";
/// JSON map of account id to that account's cleaned aliases, at most
/// [`zephium_mail::limits::MAX_ALIASES`] each, never an address of another account.
const SETTING_ALIASES: &str = "mail.aliases";
/// JSON map of account id to the format of its signature (T-699); an account
/// missing from it has a plain-text signature.
const SETTING_SIGNATURE_FORMATS: &str = "mail.signature_formats";
/// JSON array of account ids whose sign-in was refused, kept across restarts
/// so watchers do not retry until the account is updated or manually synced.
const SETTING_SIGN_IN_FAILED: &str = "mail.sign_in_failed";
/// Fork: the account ids that may send without a card, one per line (the
/// preference `assist.auto_send_accounts`).
const SETTING_AUTO_SEND_ACCOUNTS: &str = "assist.auto_send_accounts";
const EVENT_COMPOSE: &str = "zephium:mail-compose";
const EVENT_SHOW_INBOX: &str = "zephium:mail-show-inbox";
const MAX_IN_FLIGHT: usize = 8;
const MAX_DRAFT_BYTES: usize = 48 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Wire types
// ---------------------------------------------------------------------------

/// Why a mail command failed. A closed set: no server text.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailErrorV1 {
    InvalidInput,
    NotFound,
    Offline,
    Timeout,
    Tls,
    AuthFailed,
    ServerRejected,
    Protocol,
    TooLarge,
    Credentials,
    Unsupported,
    Busy,
    Internal,
    /// The outgoing server refused a recipient or the sender address.
    AddressRejected,
    /// No Trash folder: a delete needs a confirmed `permanent` flag.
    NoTrash,
    /// Mail is switched off in Settings.
    Disabled,
    /// The private window is in front: Mail is not available there.
    Private,
    /// Signing or encrypting needs a key that is missing (T-712).
    MissingKey,
    /// GnuPG is not installed (T-712).
    CryptoUnavailable,
    /// GnuPG refused, failed or was cancelled (T-712).
    CryptoFailed,
    /// An account with this address exists already (T-973).
    AlreadyAdded,
}

impl From<MailError> for MailErrorV1 {
    fn from(error: MailError) -> Self {
        match error {
            MailError::InvalidInput => Self::InvalidInput,
            MailError::NotFound => Self::NotFound,
            MailError::Offline => Self::Offline,
            MailError::Timeout => Self::Timeout,
            MailError::Tls => Self::Tls,
            MailError::AuthFailed => Self::AuthFailed,
            MailError::ServerRejected => Self::ServerRejected,
            MailError::Protocol => Self::Protocol,
            MailError::TooLarge => Self::TooLarge,
            MailError::Credentials => Self::Credentials,
            MailError::Unsupported => Self::Unsupported,
            MailError::Busy => Self::Busy,
            MailError::Internal => Self::Internal,
            MailError::AddressRejected => Self::AddressRejected,
            MailError::NoTrash => Self::NoTrash,
            MailError::MissingKey => Self::MissingKey,
            MailError::CryptoUnavailable => Self::CryptoUnavailable,
            MailError::CryptoFailed => Self::CryptoFailed,
            MailError::AlreadyAdded => Self::AlreadyAdded,
        }
    }
}

type Reply<T> = Result<T, MailErrorV1>;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailSecurityV1 {
    Tls,
    StartTls,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailEndpointV1 {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) security: MailSecurityV1,
}

/// An account as the frame sees it. There is no password field.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailAccountV1 {
    pub(crate) id: String,
    pub(crate) display_name: String,
    pub(crate) email: String,
    pub(crate) imap: MailEndpointV1,
    pub(crate) smtp: MailEndpointV1,
    pub(crate) username: String,
    pub(crate) colour: String,
    pub(crate) signature: String,
    pub(crate) save_sent_copy: bool,
    /// Set only for OAuth accounts: who they sign in with. `null` for
    /// password accounts.
    #[serde(default)]
    #[specta(optional)]
    pub(crate) oauth: Option<MailOAuthV1>,
    /// The server refused the sign-in while watching the inbox: the password
    /// or token needs attention. Cleared by updating the account or refreshing.
    #[serde(default)]
    pub(crate) sign_in_failed: bool,
    /// Other addresses (aliases) of this account, used to recognise invitations
    /// addressed to the person.
    #[serde(default)]
    #[specta(optional)]
    pub(crate) aliases: Vec<String>,
    /// How `signature` is written (T-699).
    #[serde(default)]
    #[specta(optional)]
    pub(crate) signature_format: MailSignatureFormatV1,
}

/// How a signature is written: shown and sent as text, Markdown or HTML.
/// The frame renders and cleans Markdown and HTML signatures.
#[derive(
    Clone, Copy, Debug, Default, Serialize, Deserialize, specta::Type, Eq, PartialEq, Hash,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailSignatureFormatV1 {
    #[default]
    Plain,
    Markdown,
    Html,
}

/// The OAuth identity of an account. No token.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailOAuthV1 {
    pub(crate) provider: OAuthProviderV1,
    pub(crate) client_id: String,
    pub(crate) tenant: Option<String>,
}

/// What the person typed to add or test an account. The password is read
/// once, written to the OS vault and wiped; this type is not `Debug` so it
/// cannot be formatted into a log by accident.
#[derive(Clone, Serialize, Deserialize, specta::Type)]
pub(crate) struct MailNewAccountV1 {
    pub(crate) display_name: String,
    pub(crate) email: String,
    pub(crate) imap: MailEndpointV1,
    pub(crate) smtp: MailEndpointV1,
    pub(crate) username: String,
    pub(crate) colour: String,
    pub(crate) signature: String,
    pub(crate) save_sent_copy: bool,
    /// Empty when `oauth_grant` is given.
    pub(crate) password: String,
    /// A handle from `oauth_sign_in`: signs the account in with OAuth
    /// instead of a password. Consumed by `mail_add_account`.
    #[serde(default)]
    #[specta(optional)]
    pub(crate) oauth_grant: Option<String>,
}

impl Drop for MailNewAccountV1 {
    fn drop(&mut self) {
        self.password.zeroize();
    }
}

/// Changes to an existing account. `password` is `Some` only to replace it.
#[derive(Clone, Serialize, Deserialize, specta::Type)]
pub(crate) struct MailAccountUpdateV1 {
    pub(crate) id: String,
    pub(crate) display_name: String,
    pub(crate) email: String,
    pub(crate) imap: MailEndpointV1,
    pub(crate) smtp: MailEndpointV1,
    pub(crate) username: String,
    pub(crate) colour: String,
    pub(crate) signature: String,
    pub(crate) save_sent_copy: bool,
    pub(crate) password: Option<String>,
    /// A handle from `oauth_sign_in` to sign an OAuth account in again.
    #[serde(default)]
    #[specta(optional)]
    pub(crate) oauth_grant: Option<String>,
    /// Replacement alias list; absent or `null` keeps the current aliases.
    #[serde(default)]
    #[specta(optional)]
    pub(crate) aliases: Option<Vec<String>>,
    /// New signature format; absent or `null` keeps the current one.
    #[serde(default)]
    #[specta(optional)]
    pub(crate) signature_format: Option<MailSignatureFormatV1>,
}

impl Drop for MailAccountUpdateV1 {
    fn drop(&mut self) {
        if let Some(password) = &mut self.password {
            password.zeroize();
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailAutoconfigSourceV1 {
    Ispdb,
    ProviderSubdomain,
    WellKnown,
}

/// The result of provider autoconfig. `found: false` means enter it by hand.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailAutoconfigV1 {
    pub(crate) found: bool,
    pub(crate) imap: Option<MailEndpointV1>,
    pub(crate) smtp: Option<MailEndpointV1>,
    pub(crate) username: Option<String>,
    pub(crate) provider: Option<String>,
    pub(crate) source: Option<MailAutoconfigSourceV1>,
}

/// Each server's outcome when testing an account; `None` means it worked.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailTestV1 {
    pub(crate) imap: Option<MailErrorV1>,
    pub(crate) smtp: Option<MailErrorV1>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailFolderRoleV1 {
    Inbox,
    Sent,
    Drafts,
    Trash,
    Archive,
    Junk,
    Other,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailFolderV1 {
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) delimiter: Option<String>,
    pub(crate) role: MailFolderRoleV1,
    pub(crate) unread: u32,
    pub(crate) total: u32,
    pub(crate) selectable: bool,
    /// False while `unread` and `total` are the last saved figures and fresh
    /// ones are still being read in the background (T-404).
    pub(crate) counts_known: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailAddressV1 {
    pub(crate) name: Option<String>,
    pub(crate) email: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailFlagsV1 {
    pub(crate) seen: bool,
    pub(crate) flagged: bool,
    pub(crate) answered: bool,
    pub(crate) draft: bool,
    pub(crate) deleted: bool,
}

/// One row of the message list.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq)]
pub(crate) struct MailMessageV1 {
    pub(crate) uid: u32,
    pub(crate) message_id: Option<String>,
    pub(crate) subject: String,
    pub(crate) from: Vec<MailAddressV1>,
    pub(crate) to: Vec<MailAddressV1>,
    pub(crate) cc: Vec<MailAddressV1>,
    /// Unix seconds.
    pub(crate) date: Option<f64>,
    pub(crate) flags: MailFlagsV1,
    pub(crate) size: u32,
    pub(crate) has_attachments: bool,
    pub(crate) snippet: String,
    pub(crate) in_reply_to: Option<String>,
    pub(crate) references: Vec<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailPageRequestV1 {
    /// Exclusive UID bound; `None` for the newest page.
    pub(crate) before_uid: Option<u32>,
    pub(crate) limit: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq)]
pub(crate) struct MailPageV1 {
    pub(crate) messages: Vec<MailMessageV1>,
    /// Pass as `before_uid` for the next page; `None` at the end.
    pub(crate) next_before: Option<u32>,
    pub(crate) total: u32,
    /// True when the server was unreachable and this is the local cache.
    pub(crate) from_cache: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailAttachmentV1 {
    pub(crate) part: u32,
    pub(crate) filename: String,
    pub(crate) content_type: String,
    pub(crate) size: u32,
    pub(crate) content_id: Option<String>,
    pub(crate) inline: bool,
}

/// An inline image, base64-encoded, for rewriting `cid:` references.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailInlineImageV1 {
    pub(crate) content_id: String,
    pub(crate) content_type: String,
    pub(crate) data_base64: String,
}

/// A message with its body. `html` is raw and unsanitised: the frame must
/// sanitise it before display.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq)]
pub(crate) struct MailBodyV1 {
    pub(crate) header: MailMessageV1,
    pub(crate) reply_to: Vec<MailAddressV1>,
    pub(crate) text: Option<String>,
    pub(crate) html: Option<String>,
    pub(crate) truncated: bool,
    pub(crate) attachments: Vec<MailAttachmentV1>,
    pub(crate) inline_images: Vec<MailInlineImageV1>,
    /// Calendar invitations in the message (`text/calendar` parts and `.ics`
    /// files), at most four. Read one with `mail_invitation_bytes`.
    pub(crate) invitations: Vec<MailInvitationPartV1>,
    /// How the message was signed or encrypted (T-712); absent for an
    /// ordinary message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub(crate) security: Option<crypto::MailMessageSecurityV1>,
}

/// A calendar part of a message.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailInvitationPartV1 {
    /// The attachment index, as for `mail_attachment`.
    pub(crate) part: u32,
    /// The part's `method` parameter in capitals (`REQUEST`, `CANCEL`,
    /// `REPLY`...), when it names one.
    pub(crate) method: Option<String>,
    pub(crate) filename: String,
    pub(crate) size: u32,
}

/// The `text/calendar` alternative of a reply. Only `REPLY` is accepted.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailCalendarBodyV1 {
    pub(crate) method: String,
    pub(crate) ics: String,
}

/// A remote image the backend fetched for a message, as a `data:` URL. The
/// frame substitutes it for `url` in the sanitised HTML.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailRemoteImageV1 {
    /// The address exactly as the message wrote it.
    pub(crate) url: String,
    /// `data:image/{png,jpeg,gif,webp};base64,...`
    pub(crate) data_url: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailFlagV1 {
    Seen,
    Flagged,
    Deleted,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailOutgoingAttachmentV1 {
    pub(crate) filename: String,
    pub(crate) content_type: String,
    pub(crate) data_base64: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailDraftV1 {
    pub(crate) to: Vec<MailAddressV1>,
    pub(crate) cc: Vec<MailAddressV1>,
    pub(crate) bcc: Vec<MailAddressV1>,
    pub(crate) subject: String,
    pub(crate) text: String,
    pub(crate) html: Option<String>,
    pub(crate) attachments: Vec<MailOutgoingAttachmentV1>,
    pub(crate) in_reply_to: Option<String>,
    pub(crate) references: Vec<String>,
    /// Makes the message an iMIP reply: `text` and this iCalendar text are
    /// sent as alternatives. Not allowed together with `html` or attachments.
    #[serde(default)]
    #[specta(optional)]
    pub(crate) calendar: Option<MailCalendarBodyV1>,
    /// Sign or encrypt it when it is sent (T-712).
    #[serde(default)]
    #[specta(optional)]
    pub(crate) protection: Option<crypto::MailProtectionV1>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailSendOutcomeV1 {
    /// The message went out. False never occurs: a failed send is an `Err`.
    pub(crate) sent: bool,
    /// The copy in Sent was also stored.
    pub(crate) saved_copy: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailSaveOutcomeV1 {
    Saved,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailChangeKindV1 {
    /// A folder gained messages (the inbox first).
    NewMail,
    /// Counts or flags moved.
    Counts,
    /// Messages were moved or deleted here.
    Removed,
    /// The account list changed.
    Accounts,
    /// A message scheduled to be sent later was added, sent, moved or failed (T-706).
    Scheduled,
}

/// Something in mail changed; read it again. Carries counts only: no sender,
/// subject or address, so the event can never leak mail content.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:mail-changed")]
pub(crate) struct MailChanged {
    pub(crate) account: String,
    pub(crate) kind: MailChangeKindV1,
    pub(crate) folder: Option<String>,
    /// Unread messages in `folder` after the change.
    pub(crate) unread: u32,
    /// Messages that arrived, for `NewMail`.
    pub(crate) new_messages: u32,
}

/// An address suggested while writing, from cached mail only.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailContactV1 {
    pub(crate) name: Option<String>,
    pub(crate) email: String,
}

/// The quick filter of a saved search (T-701).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailSearchFilterV1 {
    #[default]
    All,
    Unread,
    Flagged,
    Attachments,
}

/// A search saved as a folder in the sidebar (T-701). It holds no result:
/// the frame searches again each time it is opened.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailSavedSearchV1 {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) query: String,
    pub(crate) filter: MailSearchFilterV1,
    /// Reads every folder of every account, not only the inboxes.
    pub(crate) everywhere: bool,
}

impl From<zephium_mail::saved_search::SavedSearch> for MailSavedSearchV1 {
    fn from(search: zephium_mail::saved_search::SavedSearch) -> Self {
        use zephium_mail::saved_search::SearchFilter;
        Self {
            id: search.id,
            name: search.name,
            query: search.query,
            filter: match search.filter {
                SearchFilter::All => MailSearchFilterV1::All,
                SearchFilter::Unread => MailSearchFilterV1::Unread,
                SearchFilter::Flagged => MailSearchFilterV1::Flagged,
                SearchFilter::Attachments => MailSearchFilterV1::Attachments,
            },
            everywhere: search.everywhere,
        }
    }
}

impl From<MailSavedSearchV1> for zephium_mail::saved_search::SavedSearch {
    fn from(search: MailSavedSearchV1) -> Self {
        use zephium_mail::saved_search::SearchFilter;
        Self {
            id: search.id,
            name: search.name,
            query: search.query,
            filter: match search.filter {
                MailSearchFilterV1::All => SearchFilter::All,
                MailSearchFilterV1::Unread => SearchFilter::Unread,
                MailSearchFilterV1::Flagged => SearchFilter::Flagged,
                MailSearchFilterV1::Attachments => SearchFilter::Attachments,
            },
            everywhere: search.everywhere,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailRuleFieldV1 {
    From,
    To,
    Subject,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailRuleActionV1 {
    Move,
    MarkRead,
    Flag,
}

/// "If `field` contains `contains`, then `action`." `folder` is the
/// destination of a move and `null` for the other actions.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailRuleV1 {
    pub(crate) field: MailRuleFieldV1,
    pub(crate) contains: String,
    pub(crate) action: MailRuleActionV1,
    #[serde(default)]
    #[specta(optional)]
    pub(crate) folder: Option<String>,
    /// False keeps the rule but never runs it. Absent means on.
    #[serde(default = "rule_on")]
    #[specta(optional)]
    pub(crate) enabled: Option<bool>,
}

fn rule_on() -> Option<bool> {
    Some(true)
}

/// A parsed `mailto:` link: only the fields a compose window starts with.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailtoV1 {
    pub(crate) to: Vec<String>,
    pub(crate) cc: Vec<String>,
    pub(crate) bcc: Vec<String>,
    pub(crate) subject: String,
    pub(crate) body: String,
}

/// A `mailto:` link was clicked and Mail should open a prefilled message.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:mail-compose")]
pub(crate) struct MailComposeRequested {
    pub(crate) mailto: MailtoV1,
}

/// A new-mail toast was clicked and Mail should show the inboxes.
/// Carries no mail content (never a sender, subject or body).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:mail-show-inbox")]
pub(crate) struct MailShowInbox {
    pub(crate) version: u32,
}

// ---------------------------------------------------------------------------
// Conversions
// ---------------------------------------------------------------------------

fn security_in(security: MailSecurityV1) -> Security {
    match security {
        MailSecurityV1::Tls => Security::Tls,
        MailSecurityV1::StartTls => Security::StartTls,
    }
}

fn security_out(security: Security) -> MailSecurityV1 {
    match security {
        Security::Tls => MailSecurityV1::Tls,
        Security::StartTls => MailSecurityV1::StartTls,
    }
}

fn security_text(security: Security) -> &'static str {
    match security {
        Security::Tls => "tls",
        Security::StartTls => "starttls",
    }
}

fn security_parse(text: &str) -> Option<Security> {
    match text {
        "tls" => Some(Security::Tls),
        "starttls" => Some(Security::StartTls),
        _ => None,
    }
}

fn endpoint_in(endpoint: &MailEndpointV1) -> Endpoint {
    Endpoint {
        host: endpoint.host.trim().to_ascii_lowercase(),
        port: endpoint.port,
        security: security_in(endpoint.security),
    }
}

fn endpoint_out(endpoint: &Endpoint) -> MailEndpointV1 {
    MailEndpointV1 {
        host: endpoint.host.clone(),
        port: endpoint.port,
        security: security_out(endpoint.security),
    }
}

fn account_out(account: &Account) -> MailAccountV1 {
    MailAccountV1 {
        id: account.id.clone(),
        display_name: account.display_name.clone(),
        email: account.email.clone(),
        imap: endpoint_out(&account.imap),
        smtp: endpoint_out(&account.smtp),
        username: account.username.clone(),
        colour: account.colour.clone(),
        signature: account.signature.clone(),
        save_sent_copy: account.save_sent_copy,
        sign_in_failed: is_sign_in_failed(&account.id),
        oauth: match &account.auth {
            AuthKind::Password => None,
            AuthKind::Oauth {
                provider,
                client_id,
                tenant,
            } => Some(MailOAuthV1 {
                provider: (*provider).into(),
                client_id: client_id.clone(),
                tenant: tenant.clone(),
            }),
        },
        aliases: aliases_of(account),
        signature_format: signature_format_of(&account.id),
    }
}

fn account_record(account: &Account) -> MailAccountRecord {
    MailAccountRecord {
        id: account.id.clone(),
        display_name: account.display_name.clone(),
        email: account.email.clone(),
        imap_host: account.imap.host.clone(),
        imap_port: account.imap.port,
        imap_security: security_text(account.imap.security).to_owned(),
        smtp_host: account.smtp.host.clone(),
        smtp_port: account.smtp.port,
        smtp_security: security_text(account.smtp.security).to_owned(),
        username: account.username.clone(),
        colour: account.colour.clone(),
        signature: account.signature.clone(),
        save_sent_copy: account.save_sent_copy,
    }
}

/// Serializes the read-modify-write of the auth map.
static AUTH_LOCK: Mutex<()> = Mutex::new(());

fn auth_map() -> HashMap<String, AuthKind> {
    use zephium_core::ports::store::Store;
    APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_AUTH))
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

/// How an account signs in; anything unreadable is a password account.
fn auth_of(id: &str) -> AuthKind {
    auth_map().remove(id).unwrap_or_default()
}

/// Serializes the read-modify-write of the alias map.
static ALIASES_LOCK: Mutex<()> = Mutex::new(());

fn alias_map() -> HashMap<String, Vec<String>> {
    use zephium_core::ports::store::Store;
    let mut map: HashMap<String, Vec<String>> = APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_ALIASES))
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    map.retain(|id, _| mail::id_ok(id));
    map
}

fn aliases_of(account: &Account) -> Vec<String> {
    alias_map()
        .remove(&account.id)
        .and_then(|list| mail::clean_aliases(&account.email, &list).ok())
        .unwrap_or_default()
}

fn store_aliases(account: &Account, aliases: &[String]) -> Result<Vec<String>, MailError> {
    use zephium_core::ports::store::Store;
    let cleaned = mail::clean_aliases(&account.email, aliases)?;
    let _guard = ALIASES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut map = alias_map();
    if cleaned.is_empty() {
        map.remove(&account.id);
    } else {
        map.insert(account.id.clone(), cleaned.clone());
    }
    let json = serde_json::to_string(&map).map_err(|_| MailError::Internal)?;
    if APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING_ALIASES.to_owned(), json))
    {
        Ok(cleaned)
    } else {
        Err(MailError::Busy)
    }
}

/// Serializes the read-modify-write of the signature format map.
static SIGNATURE_FORMATS_LOCK: Mutex<()> = Mutex::new(());

fn signature_format_map() -> HashMap<String, MailSignatureFormatV1> {
    use zephium_core::ports::store::Store;
    let mut map: HashMap<String, MailSignatureFormatV1> = APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_SIGNATURE_FORMATS))
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    map.retain(|id, _| mail::id_ok(id));
    map
}

fn signature_format_of(id: &str) -> MailSignatureFormatV1 {
    signature_format_map().remove(id).unwrap_or_default()
}

/// Records an account's signature format; `None` forgets it (plain text).
fn store_signature_format(id: &str, format: Option<MailSignatureFormatV1>) -> bool {
    use zephium_core::ports::store::Store;
    let _guard = SIGNATURE_FORMATS_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut map = signature_format_map();
    match format {
        Some(MailSignatureFormatV1::Plain) | None => {
            if map.remove(id).is_none() {
                return true;
            }
        }
        Some(format) => {
            map.insert(id.to_owned(), format);
        }
    }
    let Ok(json) = serde_json::to_string(&map) else {
        return false;
    };
    APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING_SIGNATURE_FORMATS.to_owned(), json))
}

/// Records (or, for `None`, forgets) an account's OAuth identity.
fn set_auth(id: &str, auth: Option<AuthKind>) -> bool {
    use zephium_core::ports::store::Store;
    let _guard = AUTH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut map = auth_map();
    match auth {
        Some(kind @ AuthKind::Oauth { .. }) => map.insert(id.to_owned(), kind),
        _ => map.remove(id),
    };
    let Ok(json) = serde_json::to_string(&map) else {
        return false;
    };
    APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING_AUTH.to_owned(), json))
}

/// Serializes the read-modify-write of the order list.
static ORDER_LOCK: Mutex<()> = Mutex::new(());

fn account_order() -> Vec<String> {
    use zephium_core::ports::store::Store;
    APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_ORDER))
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn store_account_order(order: &[String]) -> bool {
    use zephium_core::ports::store::Store;
    let Ok(json) = serde_json::to_string(order) else {
        return false;
    };
    APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING_ORDER.to_owned(), json))
}

/// Serializes the read-modify-write of the auto-send list.
static AUTO_SEND_LOCK: Mutex<()> = Mutex::new(());

/// Fork: the auto-send list (`assist.auto_send_accounts`) without `account`,
/// or `None` when the list does not name it, so nothing needs storing. A
/// list the rules refuse names no account and is left alone.
fn auto_send_list_without(value: &str, account: &str) -> Option<String> {
    let mut listed = zephium_core::preferences::auto_send_accounts(value);
    if !listed.iter().any(|id| id == account) {
        return None;
    }
    listed.retain(|id| id != account);
    Some(listed.join("\n"))
}

/// Fork: a removed account loses its send-without-asking switch, so an
/// account added later with the same id starts off (best effort).
fn forget_auto_send(account: &str) {
    use zephium_core::ports::store::Store;
    let _guard = AUTO_SEND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(store) = APP_STORE.get() else {
        return;
    };
    let value = store
        .app_setting(SETTING_AUTO_SEND_ACCOUNTS)
        .unwrap_or_default();
    if let Some(kept) = auto_send_list_without(&value, account) {
        let _ = store.set_app_setting(SETTING_AUTO_SEND_ACCOUNTS.to_owned(), kept);
    }
}

/// Puts `items` in the order of `order`; items the list does not name keep
/// their relative order after the named ones. Unknown ids are ignored.
fn apply_order<T>(mut items: Vec<T>, order: &[String], id: impl Fn(&T) -> &str) -> Vec<T> {
    // A stable sort keeps the added order among the unnamed ones.
    items.sort_by_key(|item| {
        order
            .iter()
            .position(|wanted| wanted == id(item))
            .unwrap_or(usize::MAX)
    });
    items
}

/// A validated, de-duplicated copy of an order the frame sent.
fn clean_order(order: Vec<String>) -> Result<Vec<String>, MailError> {
    if order.len() > MAX_ACCOUNTS {
        return Err(MailError::InvalidInput);
    }
    let mut seen: Vec<String> = Vec::with_capacity(order.len());
    for id in order {
        if !mail::id_ok(&id) {
            return Err(MailError::InvalidInput);
        }
        if !seen.contains(&id) {
            seen.push(id);
        }
    }
    Ok(seen)
}

fn account_from_record(record: MailAccountRecord) -> Option<Account> {
    let auth = auth_of(&record.id);
    account_from_record_with(record, auth)
}

fn account_from_record_with(record: MailAccountRecord, auth: AuthKind) -> Option<Account> {
    let account = Account {
        id: record.id,
        display_name: record.display_name,
        email: record.email,
        imap: Endpoint {
            host: record.imap_host,
            port: record.imap_port,
            security: security_parse(&record.imap_security)?,
        },
        smtp: Endpoint {
            host: record.smtp_host,
            port: record.smtp_port,
            security: security_parse(&record.smtp_security)?,
        },
        username: record.username,
        colour: record.colour,
        signature: record.signature,
        save_sent_copy: record.save_sent_copy,
        auth,
    };
    account.validate().ok()?;
    Some(account)
}

fn role_out(role: FolderRole) -> MailFolderRoleV1 {
    match role {
        FolderRole::Inbox => MailFolderRoleV1::Inbox,
        FolderRole::Sent => MailFolderRoleV1::Sent,
        FolderRole::Drafts => MailFolderRoleV1::Drafts,
        FolderRole::Trash => MailFolderRoleV1::Trash,
        FolderRole::Archive => MailFolderRoleV1::Archive,
        FolderRole::Junk => MailFolderRoleV1::Junk,
        FolderRole::Other => MailFolderRoleV1::Other,
    }
}

fn folder_out(folder: &mail::Folder) -> MailFolderV1 {
    MailFolderV1 {
        path: folder.path.clone(),
        name: folder.name.clone(),
        delimiter: folder.delimiter.map(String::from),
        role: role_out(folder.role),
        unread: folder.unread,
        total: folder.total,
        selectable: folder.selectable,
        counts_known: folder.counts_known,
    }
}

fn folder_record(folder: &mail::Folder) -> MailFolderRecord {
    MailFolderRecord {
        path: folder.path.clone(),
        name: folder.name.clone(),
        delimiter: folder.delimiter.map(String::from),
        role: folder.role.as_str().to_owned(),
        unread: folder.unread,
        total: folder.total,
        uid_validity: folder.uid_validity,
        uid_next: folder.uid_next,
        highest_modseq: folder.highest_modseq,
        selectable: folder.selectable,
    }
}

fn folder_from_record(record: &MailFolderRecord) -> MailFolderV1 {
    MailFolderV1 {
        path: record.path.clone(),
        name: record.name.clone(),
        delimiter: record.delimiter.clone(),
        role: role_out(FolderRole::parse(&record.role)),
        unread: record.unread,
        total: record.total,
        selectable: record.selectable,
        counts_known: true,
    }
}

fn address_out(address: &Address) -> MailAddressV1 {
    MailAddressV1 {
        name: address.name.clone(),
        email: address.email.clone(),
    }
}

fn address_in(address: &MailAddressV1) -> Address {
    Address {
        name: address.name.clone(),
        email: address.email.trim().to_owned(),
    }
}

const FLAG_SEEN: u8 = 1;
const FLAG_FLAGGED: u8 = 2;
const FLAG_ANSWERED: u8 = 4;
const FLAG_DRAFT: u8 = 8;
const FLAG_DELETED: u8 = 16;

fn flag_bits(flags: mail::Flags) -> u8 {
    [
        (flags.seen, FLAG_SEEN),
        (flags.flagged, FLAG_FLAGGED),
        (flags.answered, FLAG_ANSWERED),
        (flags.draft, FLAG_DRAFT),
        (flags.deleted, FLAG_DELETED),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .fold(0, |bits, (_, bit)| bits | bit)
}

fn flags_from_bits(bits: u8) -> mail::Flags {
    mail::Flags {
        seen: bits & FLAG_SEEN != 0,
        flagged: bits & FLAG_FLAGGED != 0,
        answered: bits & FLAG_ANSWERED != 0,
        draft: bits & FLAG_DRAFT != 0,
        deleted: bits & FLAG_DELETED != 0,
    }
}

fn flag_kind(flag: MailFlagV1) -> (FlagKind, u8) {
    match flag {
        MailFlagV1::Seen => (FlagKind::Seen, FLAG_SEEN),
        MailFlagV1::Flagged => (FlagKind::Flagged, FLAG_FLAGGED),
        MailFlagV1::Deleted => (FlagKind::Deleted, FLAG_DELETED),
    }
}

fn message_out(header: &MessageHeader) -> MailMessageV1 {
    MailMessageV1 {
        uid: header.uid,
        message_id: header.message_id.clone(),
        subject: header.subject.clone(),
        from: header.from.iter().map(address_out).collect(),
        to: header.to.iter().map(address_out).collect(),
        cc: header.cc.iter().map(address_out).collect(),
        // Unix seconds are well inside f64's exact integer range.
        date: header.date.map(|seconds| seconds as f64),
        flags: MailFlagsV1 {
            seen: header.flags.seen,
            flagged: header.flags.flagged,
            answered: header.flags.answered,
            draft: header.flags.draft,
            deleted: header.flags.deleted,
        },
        size: header.size,
        has_attachments: header.has_attachments,
        snippet: header.snippet.clone(),
        in_reply_to: header.in_reply_to.clone(),
        references: header.references.clone(),
    }
}

fn message_record(header: &MessageHeader) -> Option<MailMessageRecord> {
    Some(MailMessageRecord {
        uid: header.uid,
        message_id: header.message_id.clone(),
        subject: header.subject.clone(),
        from_json: serde_json::to_string(&header.from).ok()?,
        to_json: serde_json::to_string(&header.to).ok()?,
        cc_json: serde_json::to_string(&header.cc).ok()?,
        date: header.date,
        flags: flag_bits(header.flags),
        size: header.size,
        has_attachments: header.has_attachments,
        snippet: header.snippet.clone(),
        in_reply_to: header.in_reply_to.clone(),
        references_json: serde_json::to_string(&header.references).ok()?,
    })
}

fn header_from_record(record: &MailMessageRecord) -> MessageHeader {
    MessageHeader {
        uid: record.uid,
        message_id: record.message_id.clone(),
        subject: record.subject.clone(),
        from: serde_json::from_str(&record.from_json).unwrap_or_default(),
        to: serde_json::from_str(&record.to_json).unwrap_or_default(),
        cc: serde_json::from_str(&record.cc_json).unwrap_or_default(),
        date: record.date,
        flags: flags_from_bits(record.flags),
        size: record.size,
        has_attachments: record.has_attachments,
        snippet: record.snippet.clone(),
        in_reply_to: record.in_reply_to.clone(),
        references: serde_json::from_str(&record.references_json).unwrap_or_default(),
    }
}

fn attachment_out(info: &AttachmentInfo) -> MailAttachmentV1 {
    MailAttachmentV1 {
        part: info.part,
        filename: info.filename.clone(),
        content_type: info.content_type.clone(),
        size: info.size,
        content_id: info.content_id.clone(),
        inline: info.inline,
    }
}

/// What the cache keeps beside the text: the attachment list and Reply-To.
#[derive(Serialize, Deserialize, Default)]
struct CachedExtras {
    attachments: Vec<AttachmentInfo>,
    reply_to: Vec<Address>,
}

#[derive(Serialize, Deserialize)]
struct CachedBody {
    text: Option<String>,
    html: Option<String>,
    extras: CachedExtras,
    truncated: bool,
}

static CACHE_KEY: Mutex<Option<CacheKey>> = Mutex::new(None);

async fn cache_key() -> Option<CacheKey> {
    if let Some(key) = CACHE_KEY.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some(key);
    }
    let loaded = tokio::task::spawn_blocking(|| cache_seal::load_or_create(&OsKeyVault))
        .await
        .ok()?
        .ok()?;
    let mut guard = CACHE_KEY.lock().unwrap_or_else(|e| e.into_inner());
    Some(guard.get_or_insert(loaded).clone())
}

fn body_out(body: &MessageBody) -> MailBodyV1 {
    use base64::Engine as _;
    MailBodyV1 {
        header: message_out(&body.header),
        reply_to: body.reply_to.iter().map(address_out).collect(),
        text: body.text.clone(),
        html: body.html.clone(),
        truncated: body.truncated,
        attachments: body.attachments.iter().map(attachment_out).collect(),
        inline_images: body
            .inline_images
            .iter()
            .map(|image| MailInlineImageV1 {
                content_id: image.content_id.clone(),
                content_type: image.content_type.clone(),
                data_base64: base64::engine::general_purpose::STANDARD.encode(&image.data),
            })
            .collect(),
        invitations: body
            .invitation_parts()
            .into_iter()
            .map(|part| MailInvitationPartV1 {
                part: part.part,
                method: part.method.clone(),
                filename: part.filename.clone(),
                size: part.size,
            })
            .collect(),
        security: body.security.as_ref().map(crypto::security_out),
    }
}

fn seal_body(
    key: &CacheKey,
    account: &str,
    folder: &str,
    uid: u32,
    body: &MessageBody,
) -> Option<Vec<u8>> {
    let payload = CachedBody {
        text: body.text.clone(),
        html: body.html.clone(),
        extras: CachedExtras {
            attachments: body.attachments.clone(),
            reply_to: body.reply_to.clone(),
        },
        truncated: body.truncated,
    };
    let plain = Zeroizing::new(serde_json::to_vec(&payload).ok()?);
    cache_seal::seal(key, &cache_seal::context(account, folder, uid), &plain).ok()
}

/// A cached body can stand in for a fetch unless the message has inline
/// images, which the cache does not keep.
fn open_body(
    key: &CacheKey,
    account: &str,
    folder: &str,
    uid: u32,
    header: &MessageHeader,
    sealed: &[u8],
) -> Option<MessageBody> {
    let plain = cache_seal::open(key, &cache_seal::context(account, folder, uid), sealed).ok()?;
    let cached: CachedBody = serde_json::from_slice(&plain).ok()?;
    if cached
        .extras
        .attachments
        .iter()
        .any(|a| a.content_id.is_some())
    {
        return None;
    }
    Some(MessageBody {
        header: header.clone(),
        reply_to: cached.extras.reply_to,
        text: cached.text,
        html: cached.html,
        truncated: cached.truncated,
        attachments: cached.extras.attachments,
        inline_images: Vec::new(),
        security: None,
    })
}

fn draft_in(draft: &MailDraftV1) -> Reply<Draft> {
    use base64::Engine as _;
    let mut total = draft.text.len() + draft.html.as_ref().map_or(0, String::len);
    let mut attachments = Vec::with_capacity(draft.attachments.len());
    for attachment in &draft.attachments {
        total = total.saturating_add(attachment.data_base64.len());
        if total > MAX_DRAFT_BYTES {
            return Err(MailErrorV1::TooLarge);
        }
        let data = base64::engine::general_purpose::STANDARD
            .decode(&attachment.data_base64)
            .map_err(|_| MailErrorV1::InvalidInput)?;
        attachments.push(OutgoingAttachment {
            filename: attachment.filename.clone(),
            content_type: attachment.content_type.clone(),
            data,
        });
    }
    if total > MAX_DRAFT_BYTES {
        return Err(MailErrorV1::TooLarge);
    }
    Ok(Draft {
        to: draft.to.iter().map(address_in).collect(),
        cc: draft.cc.iter().map(address_in).collect(),
        bcc: draft.bcc.iter().map(address_in).collect(),
        subject: draft.subject.clone(),
        text: draft.text.clone(),
        html: draft.html.clone(),
        attachments,
        in_reply_to: draft.in_reply_to.clone(),
        references: draft.references.clone(),
        calendar: draft
            .calendar
            .as_ref()
            .map(|calendar| zephium_mail::model::CalendarBody {
                method: calendar.method.clone(),
                ics: calendar.ics.clone(),
            }),
        protection: draft.protection.map(Into::into),
    })
}

fn new_account_id() -> Reply<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| MailErrorV1::Internal)?;
    let mut id = String::with_capacity(33);
    id.push('m');
    for byte in bytes {
        id.push_str(&format!("{byte:02x}"));
    }
    Ok(id)
}

/// What a folder refresh changed. The inbox decides `NewMail`.
fn classify(
    before: &[MailFolderRecord],
    after: &[mail::Folder],
) -> Option<(MailChangeKindV1, String, u32, u32)> {
    let mut counts: Option<(String, u32)> = None;
    for folder in after {
        let Some(old) = before.iter().find(|old| old.path == folder.path) else {
            continue;
        };
        let arrived = match (old.uid_next, folder.uid_next) {
            (Some(old), Some(new)) if new > old => new - old,
            _ => 0,
        };
        if arrived > 0 && folder.role == FolderRole::Inbox {
            return Some((
                MailChangeKindV1::NewMail,
                folder.path.clone(),
                folder.unread,
                arrived,
            ));
        }
        if counts.is_none() && (old.unread != folder.unread || old.total != folder.total) {
            counts = Some((folder.path.clone(), folder.unread));
        }
    }
    counts.map(|(path, unread)| (MailChangeKindV1::Counts, path, unread, 0))
}

fn mailto_out(parsed: zephium_mail::mailto::Mailto) -> MailtoV1 {
    MailtoV1 {
        to: parsed.to,
        cc: parsed.cc,
        bcc: parsed.bcc,
        subject: parsed.subject,
        body: parsed.body,
    }
}

/// Fork (T-1539): a `mailto:` link from another program as compose fields,
/// `None` when the parser refuses it.
pub(crate) fn outside_mailto(url: &str) -> Option<MailtoV1> {
    zephium_mail::mailto::parse(url).ok().map(mailto_out)
}

/// Fork (T-1539): true when at least one mail account is set up.
pub(crate) async fn has_account() -> bool {
    matches!(db(|cache| cache.accounts()).await, Ok(accounts) if !accounts.is_empty())
}

fn rule_in(rule: &MailRuleV1) -> Rule {
    Rule {
        field: match rule.field {
            MailRuleFieldV1::From => RuleField::From,
            MailRuleFieldV1::To => RuleField::To,
            MailRuleFieldV1::Subject => RuleField::Subject,
        },
        contains: rule.contains.trim().to_owned(),
        action: match rule.action {
            MailRuleActionV1::Move => RuleAction::Move,
            MailRuleActionV1::MarkRead => RuleAction::MarkRead,
            MailRuleActionV1::Flag => RuleAction::Flag,
        },
        folder: rule.folder.clone(),
        enabled: rule.enabled.unwrap_or(true),
    }
}

fn rule_out(rule: &Rule) -> MailRuleV1 {
    MailRuleV1 {
        field: match rule.field {
            RuleField::From => MailRuleFieldV1::From,
            RuleField::To => MailRuleFieldV1::To,
            RuleField::Subject => MailRuleFieldV1::Subject,
        },
        contains: rule.contains.clone(),
        action: match rule.action {
            RuleAction::Move => MailRuleActionV1::Move,
            RuleAction::MarkRead => MailRuleActionV1::MarkRead,
            RuleAction::Flag => MailRuleActionV1::Flag,
        },
        folder: rule.folder.clone(),
        enabled: Some(rule.enabled),
    }
}

/// Serializes the read-modify-write of the rule set.
static RULES_LOCK: Mutex<()> = Mutex::new(());

fn rule_set() -> rules::RuleSet {
    use zephium_core::ports::store::Store;
    APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_RULES))
        .map(|json| rules::parse_rule_set(&json))
        .unwrap_or_default()
}

fn rules_of(account: &str) -> Vec<Rule> {
    rule_set().remove(account).unwrap_or_default()
}

/// Saves one account's rules (an empty list removes them). Validation and the
/// size bound are enforced before anything is written.
fn store_rules(account: &str, new_rules: Vec<Rule>) -> Result<(), MailError> {
    use zephium_core::ports::store::Store;
    rules::validate_rules(&new_rules)?;
    let _guard = RULES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut set = rule_set();
    if new_rules.is_empty() {
        set.remove(account);
    } else {
        set.insert(account.to_owned(), new_rules);
    }
    let json = rules::serialize_rule_set(&set)?;
    if APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING_RULES.to_owned(), json))
    {
        Ok(())
    } else {
        Err(MailError::Busy)
    }
}

/// Serializes the read-modify-write of the saved contacts.
static CONTACTS_LOCK: Mutex<()> = Mutex::new(());

fn saved_contacts() -> Vec<zephium_mail::address_book::SavedContact> {
    use zephium_core::ports::store::Store;
    APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_CONTACTS))
        .map(|json| zephium_mail::address_book::parse_contacts(&json))
        .unwrap_or_default()
}

/// Saved contacts first, then addresses learned from cached mail, without
/// the same address twice, at most `limit`.
fn merge_contacts(
    saved: &[zephium_mail::address_book::SavedContact],
    learned: Vec<MailContactV1>,
    prefix: &str,
    limit: usize,
) -> Vec<MailContactV1> {
    let mut out: Vec<MailContactV1> = zephium_mail::address_book::suggest(saved, prefix, limit)
        .into_iter()
        .map(|contact| MailContactV1 {
            name: contact.name.clone(),
            email: contact.email.clone(),
        })
        .collect();
    for contact in learned {
        if out.len() >= limit {
            break;
        }
        if !out
            .iter()
            .any(|known| known.email.eq_ignore_ascii_case(&contact.email))
        {
            out.push(contact);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Runtime
// ---------------------------------------------------------------------------

/// The last preview read of each (account, folder) that found text: the UIDs
/// it asked for, sorted, and when it ended (T-1609).
type LastFills = HashMap<(String, String), (Vec<u32>, std::time::Instant)>;

/// Within this long after a fill that found text, the same UIDs asked again
/// for the folder send no second `NewMail` event (T-1609).
const REPEAT_WINDOW: Duration = Duration::from_secs(60);

/// Folders whose last fill is remembered; the one read longest ago goes first
/// (T-1609).
const LAST_FILLS_MAX: usize = 32;

struct Runtime {
    engine: MailEngine,
    watchers: Mutex<HashMap<String, std::sync::Arc<Notify>>>,
    /// Accounts whose watcher stopped because the server refused the sign-in.
    /// They stay stopped until the account is updated or the person refreshes.
    sign_in_failed: Mutex<std::collections::HashSet<String>>,
    /// Labels whose counts are being read in the background (T-404).
    pending_counts: PendingCounts,
    /// Folders whose previews are being read in the background (T-1206).
    pending_previews: Mutex<std::collections::HashSet<(String, String)>>,
    /// The last preview read of each folder that found text (T-1609).
    last_fills: Mutex<LastFills>,
    /// The folder each account has open, when it is not the Inbox (T-408). The
    /// account's extra watcher follows it while Mail may watch.
    open_folders: Mutex<HashMap<String, String>>,
    /// The running extra watchers, at most one per account (T-408).
    folder_watchers: Mutex<HashMap<String, FolderWatch>>,
}

/// An extra watcher: the folder it waits on and the handle that stops it.
struct FolderWatch {
    folder: String,
    stop: std::sync::Arc<Notify>,
}

/// Per account, the folders whose counts a background read is still filling
/// in. One read per account at a time.
#[derive(Default)]
struct PendingCounts(Mutex<HashMap<String, std::collections::HashSet<String>>>);

impl PendingCounts {
    fn lock(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<String, std::collections::HashSet<String>>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Records a read of `paths` for `account`; false when there is nothing
    /// to read or a read for that account is already under way.
    fn begin(&self, account: &str, paths: &[String]) -> bool {
        let mut pending = self.lock();
        if paths.is_empty() || pending.contains_key(account) {
            return false;
        }
        pending.insert(account.to_owned(), paths.iter().cloned().collect());
        true
    }

    fn finish(&self, account: &str) {
        self.lock().remove(account);
    }

    /// Marks the folders still waiting for their counts.
    fn mark(&self, account: &str, folders: &mut [MailFolderV1]) {
        let pending = self.lock();
        let Some(paths) = pending.get(account) else {
            return;
        };
        for folder in folders {
            if paths.contains(&folder.path) {
                folder.counts_known = false;
            }
        }
    }
}

fn runtime() -> std::sync::Arc<Runtime> {
    static RUNTIME: OnceLock<std::sync::Arc<Runtime>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            let engine = MailEngine::new(
                std::sync::Arc::new(TlsConnectorImpl),
                std::sync::Arc::new(OsVault),
                std::sync::Arc::new(LettreSender),
            )
            .with_tokens(oauth::token_manager())
            .with_crypto(crypto::backend());
            engine.set_accepted_keys(crypto::accepted());
            std::sync::Arc::new(Runtime {
                engine,
                watchers: Mutex::new(HashMap::new()),
                sign_in_failed: Mutex::new(load_sign_in_failed()),
                pending_counts: PendingCounts::default(),
                pending_previews: Mutex::default(),
                last_fills: Mutex::default(),
                open_folders: Mutex::new(HashMap::new()),
                folder_watchers: Mutex::new(HashMap::new()),
            })
        })
        .clone()
}

static ADMISSION: Semaphore = Semaphore::const_new(MAX_IN_FLIGHT);

/// Server searches in flight at once (T-777). They take their own permits, so
/// a search of every folder on a slow server never fills the ones opening a
/// message or listing a folder need; the engine runs one search per account.
const MAX_SEARCHES_IN_FLIGHT: usize = 4;
static SEARCH_ADMISSION: Semaphore = Semaphore::const_new(MAX_SEARCHES_IN_FLIGHT);

/// Mail is on unless Settings switched it off. The Settings worker owns the
/// `mail.enabled` key; until it writes one this stays on, so the backend is
/// usable, and an explicit `false` shuts every command.
pub(crate) fn enabled() -> bool {
    use zephium_core::ports::store::Store;
    !matches!(
        APP_STORE
            .get()
            .and_then(|store| store.app_setting(SETTING_ENABLED))
            .as_deref(),
        Some("false" | "0" | "off")
    )
}

fn admission(private: bool, enabled: bool) -> Result<(), MailErrorV1> {
    if private {
        return Err(MailErrorV1::Private);
    }
    if !enabled {
        return Err(MailErrorV1::Disabled);
    }
    Ok(())
}

fn gate(
    caller: &WebviewWindow,
    command: &'static str,
) -> Reply<tokio::sync::SemaphorePermit<'static>> {
    gate_on(caller, command, &ADMISSION)
}

/// The caller may act on Mail and Mail is running.
fn authorized(caller: &WebviewWindow, command: &'static str) -> Reply<()> {
    // A popped-out mail window (T-714) acts on Mail as the main window does.
    if !authorize(caller, CallerPolicy::MainOrMail, command)
        || shutdown_started(caller.app_handle())
    {
        return Err(MailErrorV1::Internal);
    }
    Ok(())
}

/// [`gate`] over the given permits (T-777: searches have their own).
fn gate_on(
    caller: &WebviewWindow,
    command: &'static str,
    permits: &'static Semaphore,
) -> Reply<tokio::sync::SemaphorePermit<'static>> {
    authorized(caller, command)?;
    admission(crate::private_window::private_in_front(), enabled())?;
    permit(permits)
}

/// A permit, or `Busy` at once: a command never waits for one.
fn permit(permits: &'static Semaphore) -> Reply<tokio::sync::SemaphorePermit<'static>> {
    permits.try_acquire().map_err(|_| MailErrorV1::Busy)
}

fn log(command: &str, ok: bool) {
    // Codes only: never an address, host, folder, subject or URL.
    write_diagnostic(format_args!("mail: command={command} ok={ok}"));
}

fn diagnostic_line(command: &str, ok: bool, ms: u128) -> String {
    let clean = if !command.is_empty()
        && command.len() <= 32
        && command
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        command
    } else {
        "unknown"
    };
    format!("mail: command={clean} ok={ok} ms={ms}")
}

fn phase_diagnostic_line(kind: &'static str, timings: zephium_mail::imap::Timings) -> String {
    format!(
        "mail: phase connect={}ms select={}ms fetch={}ms reused={} new={} known={} bytes={} kind={kind}",
        timings.connect_ms,
        timings.select_ms,
        timings.fetch_ms,
        timings.reused,
        timings.new_rows,
        timings.known_rows,
        timings.bytes
    )
}

/// What one background read of previews asked for and got: counts only.
fn previews_line(
    kind: &'static str,
    asked: usize,
    fill: zephium_mail::engine::PreviewFill,
    ms: u128,
) -> String {
    format!(
        "mail: previews ok={} asked={asked} rows={} text={} bytes={} ms={ms} kind={kind}",
        fill.failed.is_none(),
        fill.rows,
        fill.with_text,
        fill.bytes
    )
}

/// A preview read that repeated the last one: the count of UIDs only.
fn previews_repeated_line(asked: usize) -> String {
    format!("mail: previews repeated asked={asked}")
}

/// True when `key` asks for exactly the UIDs of its last fill that found text,
/// within `REPEAT_WINDOW` of that fill. `asked` is sorted. The clock is passed
/// in, so the decision is a plain function (T-1609).
fn previews_repeat(
    last: &LastFills,
    key: &(String, String),
    asked: &[u32],
    now: std::time::Instant,
) -> bool {
    last.get(key).is_some_and(|(uids, at)| {
        uids == asked && now.saturating_duration_since(*at) < REPEAT_WINDOW
    })
}

/// Remembers the fill of `key` that found text. When the map is full and the
/// folder is new, the folder read longest ago is dropped (T-1609).
fn remember_fill(
    last: &mut LastFills,
    key: (String, String),
    asked: Vec<u32>,
    at: std::time::Instant,
) {
    if !last.contains_key(&key) && last.len() >= LAST_FILLS_MAX {
        let oldest = last
            .iter()
            .min_by_key(|(_, (_, at))| *at)
            .map(|(known, _)| known.clone());
        if let Some(oldest) = oldest {
            last.remove(&oldest);
        }
    }
    last.insert(key, (asked, at));
}

fn log_ms(command: &str, ok: bool, started: std::time::Instant) {
    // Numbers and closed command names only: never an address, host, folder, subject or URL.
    write_diagnostic(format_args!(
        "{}",
        diagnostic_line(command, ok, started.elapsed().as_millis())
    ));
}

/// How an account signs in, as a closed word for the log.
fn account_kind(auth: &AuthKind) -> &'static str {
    use zephium_oauth::provider::Provider;
    match auth {
        AuthKind::Password => "imap",
        AuthKind::Oauth {
            provider: Provider::Google,
            ..
        } => "gmail",
        AuthKind::Oauth {
            provider: Provider::Microsoft,
            ..
        } => "outlook",
    }
}

/// Why a search failed. Closed words only, never the error's text. A search
/// the person stopped ends as [`MailError::Busy`], so `busy` is not a fault.
fn search_failed_line(kind: &'static str, error: MailError) -> String {
    let cause = match error {
        MailError::InvalidInput => "invalid_input",
        MailError::NotFound => "not_found",
        MailError::Offline => "offline",
        MailError::Timeout => "timeout",
        MailError::Tls => "tls",
        MailError::AuthFailed => "auth_failed",
        MailError::ServerRejected => "server_rejected",
        MailError::Protocol => "protocol",
        MailError::TooLarge => "too_large",
        MailError::AddressRejected => "address_rejected",
        MailError::NoTrash => "no_trash",
        MailError::Credentials => "credentials",
        MailError::Unsupported => "unsupported",
        MailError::Busy => "busy",
        MailError::Internal => "internal",
        MailError::MissingKey => "missing_key",
        MailError::CryptoUnavailable => "crypto_unavailable",
        MailError::CryptoFailed => "crypto_failed",
        MailError::AlreadyAdded => "already_added",
    };
    format!("mail: search_failed kind={kind} cause={cause}")
}

/// Runs `job` on the storage thread.
async fn db<R: Send + 'static>(
    job: impl FnOnce(&mut zephium_store::mail_cache::MailCache<'_>) -> CacheResult<R> + Send + 'static,
) -> Result<R, MailError> {
    let store = APP_STORE.get().ok_or(MailError::Internal)?.clone();
    tokio::task::spawn_blocking(move || store.with_mail_cache(job))
        .await
        .map_err(|_| MailError::Internal)?
        .ok_or(MailError::Busy)?
        .map_err(|_| MailError::Internal)
}

async fn load_account(id: &str) -> Result<Account, MailError> {
    if !mail::id_ok(id) {
        return Err(MailError::InvalidInput);
    }
    let wanted = id.to_owned();
    let record = db(move |cache| cache.account(&wanted)).await?;
    record
        .and_then(account_from_record)
        .ok_or(MailError::NotFound)
}

fn emit(app: &tauri::AppHandle, event: &MailChanged) {
    emit_to_privileged(app, MAIN_LABEL, EVENT, event);
    for label in crate::mail_window::labels(app) {
        emit_to_privileged(app, &label, EVENT, event);
    }
}

async fn refresh_folders(
    app: &tauri::AppHandle,
    runtime: &Runtime,
    account: &Account,
) -> Result<Vec<mail::Folder>, MailError> {
    let listed = runtime.engine.folders(account).await?;
    let id = account.id.clone();
    let (before, mut live) = db(move |cache| {
        let before = cache.folders(&id)?;
        // Labels listed without counts keep what was saved (T-404), so no
        // count drops to zero and no UIDVALIDITY is forgotten meanwhile.
        let mut live = listed;
        keep_saved_counts(&mut live, &before);
        let records: Vec<MailFolderRecord> = live.iter().map(folder_record).collect();
        cache.replace_folders(&id, &records)?;
        Ok((before, live))
    })
    .await?;
    let mut change = if before.is_empty() {
        None
    } else {
        classify(&before, &live)
    };
    if let Some((kind, folder, unread, arrived)) = change.as_mut() {
        if *kind == MailChangeKindV1::NewMail {
            let first_new = before
                .iter()
                .find(|old| old.path == *folder)
                .and_then(|old| old.uid_next);
            if let Some(first_new) = first_new {
                if let Some((fresh, silenced)) =
                    run_rules(app, runtime, account, folder, first_new, &live).await
                {
                    *unread = fresh
                        .iter()
                        .find(|candidate| candidate.path == *folder)
                        .map_or(*unread, |candidate| candidate.unread);
                    *arrived = arrived.saturating_sub(silenced);
                    if *arrived == 0 {
                        *kind = MailChangeKindV1::Counts;
                    }
                    live = fresh;
                }
            }
        }
    }
    if let Some((MailChangeKindV1::NewMail, folder, _, arrived)) = change.as_ref() {
        // A count only, so a missing new-mail toast can be traced (T-798).
        write_diagnostic(format_args!("mail: new_mail arrived={arrived}"));
        let old = before.iter().find(|old| old.path == *folder);
        let now = live.iter().find(|candidate| candidate.path == *folder);
        if let (Some(old), Some(now)) = (old, now) {
            if let Some(arrival) = arrival_range(&account.id, folder, old, now, *arrived) {
                note_arrival(arrival);
            }
        }
    }
    if let Some((kind, folder, unread, new_messages)) = change {
        emit(
            app,
            &MailChanged {
                account: account.id.clone(),
                kind,
                folder: Some(folder),
                unread,
                new_messages,
            },
        );
    }
    Ok(live)
}

/// For folders listed without counts, takes the saved figures. The flag stays
/// false: they are not fresh, and the background read replaces them.
fn keep_saved_counts(live: &mut [mail::Folder], saved: &[MailFolderRecord]) {
    for folder in live.iter_mut().filter(|folder| !folder.counts_known) {
        if let Some(old) = saved.iter().find(|old| old.path == folder.path) {
            folder.unread = old.unread;
            folder.total = old.total;
            folder.uid_validity = old.uid_validity;
            folder.uid_next = old.uid_next;
            folder.highest_modseq = old.highest_modseq;
        }
    }
}

/// The folders a listing left without counts.
fn uncounted(live: &[mail::Folder]) -> Vec<String> {
    live.iter()
        .filter(|folder| folder.selectable && !folder.counts_known)
        .map(|folder| folder.path.clone())
        .collect()
}

/// Writes counts read later into saved folder records; a folder no longer
/// saved is skipped.
fn apply_saved_counts(records: &mut [MailFolderRecord], counts: &[mail::FolderCounts]) {
    for counted in counts {
        if let Some(record) = records.iter_mut().find(|r| r.path == counted.path) {
            record.unread = counted.unread;
            record.total = counted.total;
            record.uid_validity = counted.uid_validity;
            record.uid_next = counted.uid_next;
            record.highest_modseq = counted.highest_modseq;
        }
    }
}

/// Writes only how many messages and unread ones a saved folder holds. UIDNEXT
/// and the rest stay: a refresh compares them to see new mail.
fn apply_saved_totals(records: &mut [MailFolderRecord], counts: &[mail::FolderCounts]) {
    for counted in counts {
        if let Some(record) = records.iter_mut().find(|r| r.path == counted.path) {
            record.unread = counted.unread;
            record.total = counted.total;
        }
    }
}

/// Counts `paths` again in the background after messages left or entered them
/// (T-1454), and the Trash folder too with `trash`. Without this the saved
/// counts stay old until the next full refresh. Refused like every background
/// read while a private window is in front or Mail is off.
fn recount(app: &tauri::AppHandle, account: &Account, mut paths: Vec<String>, trash: bool) {
    let (app, account) = (app.clone(), account.clone());
    tauri::async_runtime::spawn(async move {
        let started = std::time::Instant::now();
        let admit = || {
            !shutdown_started(&app)
                && admission(crate::private_window::private_in_front(), enabled()).is_ok()
        };
        let outcome = async {
            if !admit() {
                return Ok(false);
            }
            if trash {
                let id = account.id.clone();
                let saved = db(move |cache| cache.folders(&id)).await?;
                paths.extend(
                    saved
                        .into_iter()
                        .find(|record| FolderRole::parse(&record.role) == FolderRole::Trash)
                        .map(|record| record.path),
                );
            }
            paths.sort_unstable();
            paths.dedup();
            let counts = runtime().engine.label_counts(&account, &paths).await?;
            if !admit() {
                return Ok(false);
            }
            let id = account.id.clone();
            db(move |cache| {
                let mut records = cache.folders(&id)?;
                apply_saved_totals(&mut records, &counts);
                cache.replace_folders(&id, &records)
            })
            .await?;
            Ok::<_, MailError>(true)
        }
        .await;
        log_ms("recount", outcome.is_ok(), started);
        if outcome == Ok(true) {
            emit(
                &app,
                &MailChanged {
                    account: account.id.clone(),
                    kind: MailChangeKindV1::Counts,
                    folder: None,
                    unread: 0,
                    new_messages: 0,
                },
            );
        }
    });
}

/// The background read of label counts (T-404): refused while a private
/// window is in front or Mail is off, before reading and again before saving;
/// saves the counts and announces them once at the end. The account is always
/// released from `pending`, whatever happened.
async fn fill_label_counts<C, S, SF>(
    pending: &PendingCounts,
    account: &str,
    admit: impl Fn() -> Result<(), MailErrorV1>,
    count: C,
    save: S,
    announce: impl FnOnce(),
) -> Result<usize, MailErrorV1>
where
    C: std::future::Future<Output = Result<Vec<mail::FolderCounts>, MailError>>,
    S: FnOnce(Vec<mail::FolderCounts>) -> SF,
    SF: std::future::Future<Output = Result<(), MailError>>,
{
    let outcome = async {
        admit()?;
        let counts = count.await.map_err(MailErrorV1::from)?;
        admit()?;
        let read = counts.len();
        save(counts).await.map_err(MailErrorV1::from)?;
        Ok(read)
    }
    .await;
    pending.finish(account);
    if outcome.is_ok() {
        announce();
    }
    outcome
}

/// Starts the background read of the labels `live` left without counts,
/// unless one is already running for the account.
fn spawn_label_counts(
    app: &tauri::AppHandle,
    runtime: &std::sync::Arc<Runtime>,
    account: &Account,
    live: &[mail::Folder],
) {
    let paths = uncounted(live);
    if !runtime.pending_counts.begin(&account.id, &paths) {
        return;
    }
    let app = app.clone();
    let runtime = runtime.clone();
    let account = account.clone();
    tauri::async_runtime::spawn(async move {
        let started = std::time::Instant::now();
        let id = account.id.clone();
        let saved_id = id.clone();
        let admit_app = app.clone();
        let outcome = fill_label_counts(
            &runtime.pending_counts,
            &id,
            || {
                if shutdown_started(&admit_app) {
                    return Err(MailErrorV1::Internal);
                }
                admission(crate::private_window::private_in_front(), enabled())
            },
            runtime.engine.label_counts(&account, &paths),
            move |counts| async move {
                db(move |cache| {
                    let mut records = cache.folders(&saved_id)?;
                    apply_saved_counts(&mut records, &counts);
                    cache.replace_folders(&saved_id, &records)
                })
                .await
            },
            || {
                emit(
                    &app,
                    &MailChanged {
                        account: id.clone(),
                        kind: MailChangeKindV1::Counts,
                        folder: None,
                        unread: 0,
                        new_messages: 0,
                    },
                );
            },
        )
        .await;
        log_ms("label_counts", outcome.is_ok(), started);
    });
}

/// Runs the account's rules over the Inbox mail a sync just found (UIDs from
/// `first_new`). Returns the refreshed folder list and how many of the new
/// messages the rules took out of the alert (moved or marked read), or `None`
/// when no rule ran or none changed anything. Never fails a sync: the rules
/// are best effort and report nothing but a code to the diagnostic log.
async fn run_rules(
    app: &tauri::AppHandle,
    runtime: &Runtime,
    account: &Account,
    inbox: &str,
    first_new: u32,
    folders: &[mail::Folder],
) -> Option<(Vec<mail::Folder>, u32)> {
    let account_rules = rules_of(&account.id);
    if account_rules.is_empty() {
        return None;
    }
    let run = runtime
        .engine
        .apply_rules(account, inbox, &account_rules, first_new, folders)
        .await;
    log("rules", run.is_ok());
    let run = run.ok().filter(rules::RuleRun::changed)?;
    let (id, path) = (account.id.clone(), inbox.to_owned());
    let (seen, flagged, moved) = (run.seen.clone(), run.flagged.clone(), run.moved.clone());
    // The cache is an aid: it follows the server where it already has the rows.
    let _ = db(move |cache| {
        cache.update_flag_bit(&id, &path, &seen, FLAG_SEEN, true)?;
        cache.update_flag_bit(&id, &path, &flagged, FLAG_FLAGGED, true)?;
        cache.remove_messages(&id, &path, &moved)?;
        Ok(())
    })
    .await;
    if !run.moved.is_empty() {
        announce_removed(app, &account.id, inbox);
    }
    let mut silenced: Vec<u32> = run.seen.iter().chain(&run.moved).copied().collect();
    silenced.sort_unstable();
    silenced.dedup();
    let fresh = runtime.engine.folders(account).await.ok()?;
    let id = account.id.clone();
    let records: Vec<MailFolderRecord> = fresh.iter().map(folder_record).collect();
    let _ = db(move |cache| cache.replace_folders(&id, &records)).await;
    Some((fresh, u32::try_from(silenced.len()).unwrap_or(u32::MAX)))
}

/// Starts a watcher task. `folder` None is the account's Inbox watcher; `Some`
/// is the extra watcher of the open folder (T-408).
fn spawn_watcher(
    app: tauri::AppHandle,
    runtime: std::sync::Arc<Runtime>,
    account_id: String,
    folder: Option<String>,
    stop: std::sync::Arc<Notify>,
) {
    tauri::async_runtime::spawn(async move {
        watch_loop(&app, &runtime, &account_id, folder.as_deref(), &stop).await;
        forget_watcher(&runtime, &account_id, folder.is_some(), &stop);
    });
}

/// Drops the handle of a finished watcher, unless a newer one replaced it.
fn forget_watcher(runtime: &Runtime, account_id: &str, extra: bool, stop: &std::sync::Arc<Notify>) {
    if extra {
        if let Ok(mut watches) = runtime.folder_watchers.lock() {
            if watches
                .get(account_id)
                .is_some_and(|watch| std::sync::Arc::ptr_eq(&watch.stop, stop))
            {
                watches.remove(account_id);
            }
        }
        return;
    }
    if let Ok(mut watchers) = runtime.watchers.lock() {
        if watchers
            .get(account_id)
            .is_some_and(|current| std::sync::Arc::ptr_eq(current, stop))
        {
            watchers.remove(account_id);
        }
    }
}

/// Waits for new mail in the Inbox (`folder` None) or in the one open folder,
/// until `stop` is notified, the account goes away or Mail is switched off.
async fn watch_loop(
    app: &tauri::AppHandle,
    runtime: &std::sync::Arc<Runtime>,
    account_id: &str,
    folder: Option<&str>,
    stop: &std::sync::Arc<Notify>,
) {
    const POLL: Duration = Duration::from_secs(120);
    let mut backoff = 5u64;
    let mut recheck = false;
    let mut refusals = 0_u8;
    loop {
        // Switched off or shutting down: end without touching the server.
        if shutdown_started(app) || !enabled() {
            break;
        }
        let Ok(account) = load_account(account_id).await else {
            break;
        };
        if recheck {
            // Mail that came while no IDLE was listening (T-811).
            read_after_watch(app, runtime, &account, folder, false).await;
        }
        let outcome = watch_target(runtime, &account, folder, stop).await;
        recheck = recheck_after_watch(&outcome);
        refusals = match &outcome {
            Err(MailError::AuthFailed) => refusals.saturating_add(1),
            Ok(_) | Err(MailError::Unsupported) => 0,
            // Offline says nothing about the sign-in.
            Err(_) => refusals,
        };
        let pause = match outcome {
            Ok(WatchOutcome::Stopped) => break,
            Ok(WatchOutcome::Changed) => {
                backoff = 5;
                read_after_watch(app, runtime, &account, folder, true).await;
                None
            }
            Ok(WatchOutcome::Idle) => {
                backoff = 5;
                None
            }
            // No IDLE: poll instead.
            Err(MailError::Unsupported) => {
                read_after_watch(app, runtime, &account, folder, false).await;
                Some(POLL)
            }
            Err(error) => {
                // Only the error's short kind, never the account or server.
                write_diagnostic(format_args!(
                    "mail: watch failed kind={error} extra={}",
                    folder.is_some()
                ));
                let spared = refusals == 1 && account.auth.oauth_config().is_some();
                match watch_failure(error, backoff, spared) {
                    WatchStep::StopSignIn => {
                        set_sign_in_failed(app, runtime, account_id, true);
                        break;
                    }
                    WatchStep::Retry { wait, next } => {
                        backoff = next;
                        Some(wait)
                    }
                }
            }
        };
        if let Some(wait) = pause {
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = stop.notified() => break,
            }
        }
    }
}

/// One IDLE (or poll) wait on the Inbox or on the extra folder.
async fn watch_target(
    runtime: &Runtime,
    account: &Account,
    folder: Option<&str>,
    stop: &Notify,
) -> Result<WatchOutcome, MailError> {
    match folder {
        None => runtime.engine.watch_inbox(account, stop).await,
        Some(folder) => runtime.engine.watch_folder(account, folder, stop).await,
    }
}

/// Reads the folder list again after a wait. The Inbox keeps its own refresh,
/// whose `classify` raises `new_mail`. An extra folder announces its change as
/// `new_mail` too (T-408): `changed` means the server reported one, otherwise
/// only arrivals (a higher UIDNEXT) are announced.
async fn read_after_watch(
    app: &tauri::AppHandle,
    runtime: &std::sync::Arc<Runtime>,
    account: &Account,
    folder: Option<&str>,
    changed: bool,
) {
    let Some(folder) = folder else {
        let _ = refresh_folders(app, runtime, account).await;
        return;
    };
    let id = account.id.clone();
    let before = db(move |cache| cache.folders(&id))
        .await
        .unwrap_or_default();
    let Ok(live) = refresh_folders(app, runtime, account).await else {
        return;
    };
    let Some(now) = live.iter().find(|candidate| candidate.path == folder) else {
        return;
    };
    let was = before
        .iter()
        .find(|old| old.path == folder)
        .and_then(|old| old.uid_next);
    let arrived = matches!((was, now.uid_next), (Some(old), Some(new)) if new > old);
    if !changed && !arrived {
        return;
    }
    // Not the Inbox: its arrivals stay out of the alert count (T-033), so the
    // event carries no `new_messages`. The frame only re-reads the list.
    emit(
        app,
        &MailChanged {
            account: account.id.clone(),
            kind: MailChangeKindV1::NewMail,
            folder: Some(folder.to_owned()),
            unread: now.unread,
            new_messages: 0,
        },
    );
}

/// How often the supervisor compares the running watchers with the accounts
/// and the `mail.enabled` switch.
const WATCH_RECONCILE: Duration = Duration::from_secs(15);
/// The first watcher pass comes this long after launch (T-416), as the
/// calendar's start-up work does.
const WATCH_START_DELAY: Duration = Duration::from_secs(8);

/// What the supervisor does: `(accounts to start, watchers to stop)`. With
/// Mail off every watcher stops and none starts; with Mail on each account
/// has one watcher and a watcher of a removed account stops.
fn watcher_plan(
    on: bool,
    running: &std::collections::HashSet<String>,
    accounts: &[String],
    blocked: &std::collections::HashSet<String>,
) -> (Vec<String>, Vec<String>) {
    if !on {
        let mut stop: Vec<String> = running.iter().cloned().collect();
        stop.sort();
        return (Vec::new(), stop);
    }
    let start = accounts
        .iter()
        .filter(|id| !running.contains(*id) && !blocked.contains(*id))
        .cloned()
        .collect();
    let mut stop: Vec<String> = running
        .iter()
        .filter(|id| !accounts.contains(id))
        .cloned()
        .collect();
    stop.sort();
    (start, stop)
}

/// Longest wait between two watcher attempts after failures.
const WATCH_BACKOFF_CAP: u64 = 3600;

/// The pause before a provider's refusal is asked about once more.
const SECOND_SIGN_IN: Duration = Duration::from_secs(60);

/// What a watcher does after a failed attempt.
#[derive(Debug, Eq, PartialEq)]
enum WatchStep {
    /// The server refused the sign-in: stop, and say so, until the account is
    /// updated or the person refreshes. Retrying would only hammer the server
    /// and may lock the account.
    StopSignIn,
    /// Any other failure: wait, doubling up to an hour.
    Retry { wait: Duration, next: u64 },
}

/// Whether the watcher reads the folder again before its next wait (T-811).
/// A renewal or a failed wait leaves a gap with no IDLE listening, and a
/// connection a VPN or router dropped silently hears nothing at all, so mail
/// may have come unannounced. A change is read at once; no IDLE polls anyway.
fn recheck_after_watch(outcome: &Result<WatchOutcome, MailError>) -> bool {
    match outcome {
        Ok(WatchOutcome::Idle) => true,
        Ok(WatchOutcome::Changed | WatchOutcome::Stopped) => false,
        Err(MailError::Unsupported) => false,
        Err(_) => true,
    }
}

/// What the watcher does after `error`.
///
/// `spared`: the account signs in with a provider and this is the first
/// refusal in a row. Providers refuse a good sign-in now and then, so one more
/// try with a new token comes a minute later (T-1259).
fn watch_failure(error: MailError, backoff: u64, spared: bool) -> WatchStep {
    match error {
        MailError::AuthFailed if spared => WatchStep::Retry {
            wait: SECOND_SIGN_IN,
            next: backoff,
        },
        MailError::AuthFailed | MailError::Credentials => WatchStep::StopSignIn,
        _ => WatchStep::Retry {
            wait: Duration::from_secs(backoff),
            next: (backoff * 2).min(WATCH_BACKOFF_CAP),
        },
    }
}

fn parse_sign_in_failed(json: &str) -> std::collections::HashSet<String> {
    serde_json::from_str::<Vec<String>>(json)
        .unwrap_or_default()
        .into_iter()
        .filter(|id| mail::id_ok(id))
        .collect()
}

fn serialize_sign_in_failed(set: &std::collections::HashSet<String>) -> Option<String> {
    let mut ids: Vec<&str> = set.iter().map(String::as_str).collect();
    ids.sort_unstable();
    serde_json::to_string(&ids).ok()
}

fn load_sign_in_failed() -> std::collections::HashSet<String> {
    use zephium_core::ports::store::Store;
    APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_SIGN_IN_FAILED))
        .map(|json| parse_sign_in_failed(&json))
        .unwrap_or_default()
}

fn save_sign_in_failed(set: &std::collections::HashSet<String>) {
    use zephium_core::ports::store::Store;
    if let (Some(json), Some(store)) = (serialize_sign_in_failed(set), APP_STORE.get()) {
        let _ = store.set_app_setting(SETTING_SIGN_IN_FAILED.to_owned(), json);
    }
}

fn is_sign_in_failed(account_id: &str) -> bool {
    runtime()
        .sign_in_failed
        .lock()
        .is_ok_and(|failed| failed.contains(account_id))
}

/// Records or clears the sign-in state and tells the frame when it changed.
fn set_sign_in_failed(app: &tauri::AppHandle, runtime: &Runtime, account_id: &str, failed: bool) {
    let changed = runtime.sign_in_failed.lock().is_ok_and(|mut set| {
        let changed = if failed {
            set.insert(account_id.to_owned())
        } else {
            set.remove(account_id)
        };
        if changed {
            save_sign_in_failed(&set);
        }
        changed
    });
    if changed {
        emit(
            app,
            &MailChanged {
                account: account_id.to_owned(),
                kind: MailChangeKindV1::Accounts,
                folder: None,
                unread: 0,
                new_messages: 0,
            },
        );
    }
}

/// Starts the account's watcher. A running one is kept unless `restart`.
fn start_watcher(
    app: &tauri::AppHandle,
    runtime: &std::sync::Arc<Runtime>,
    account_id: &str,
    restart: bool,
) -> Result<(), MailError> {
    if restart {
        // The account changed: a refused sign-in deserves a new try.
        set_sign_in_failed(app, runtime, account_id, false);
    }
    let mut watchers = runtime.watchers.lock().map_err(|_| MailError::Internal)?;
    if watchers.contains_key(account_id) && !restart {
        return Ok(());
    }
    if let Some(old) = watchers.remove(account_id) {
        old.notify_one();
    }
    let stop = std::sync::Arc::new(Notify::new());
    watchers.insert(account_id.to_owned(), stop.clone());
    drop(watchers);
    spawn_watcher(
        app.clone(),
        runtime.clone(),
        account_id.to_owned(),
        None,
        stop,
    );
    Ok(())
}

/// The folder an account's extra watcher should follow: the open folder, when
/// Mail may watch now (`allowed`) and the account is not refused a sign-in.
fn wanted_folder(open: Option<String>, allowed: bool, refused: bool) -> Option<String> {
    if allowed && !refused {
        open
    } else {
        None
    }
}

/// Makes the account's extra watcher follow `wanted` (T-408): starts it, stops
/// the one it replaces, or stops it when `wanted` is None. Returns the new
/// watcher to spawn. An account never has more than one extra watcher.
fn change_folder_watch(
    watches: &mut HashMap<String, FolderWatch>,
    account_id: &str,
    wanted: Option<&str>,
) -> Option<(String, std::sync::Arc<Notify>)> {
    let same = watches
        .get(account_id)
        .is_some_and(|watch| Some(watch.folder.as_str()) == wanted);
    if same {
        return None;
    }
    if let Some(old) = watches.remove(account_id) {
        old.stop.notify_one();
    }
    let folder = wanted?;
    let stop = std::sync::Arc::new(Notify::new());
    watches.insert(
        account_id.to_owned(),
        FolderWatch {
            folder: folder.to_owned(),
            stop: stop.clone(),
        },
    );
    Some((folder.to_owned(), stop))
}

/// Brings the account's extra watcher in line with the folder it has open.
/// `allowed` is false while Mail is off, a private window is in front, shutdown
/// started or the account is gone: then the watcher stops and waits.
fn apply_folder_watch(
    app: &tauri::AppHandle,
    runtime: &std::sync::Arc<Runtime>,
    account_id: &str,
    allowed: bool,
) {
    let refused = runtime
        .sign_in_failed
        .lock()
        .is_ok_and(|set| set.contains(account_id));
    let open = runtime
        .open_folders
        .lock()
        .ok()
        .and_then(|open| open.get(account_id).cloned());
    let wanted = wanted_folder(open, allowed, refused);
    let started =
        runtime.folder_watchers.lock().ok().and_then(|mut watches| {
            change_folder_watch(&mut watches, account_id, wanted.as_deref())
        });
    if let Some((folder, stop)) = started {
        spawn_watcher(
            app.clone(),
            runtime.clone(),
            account_id.to_owned(),
            Some(folder),
            stop,
        );
    }
}

/// The folder an extra watch follows. The Inbox has its own watcher, so it is
/// not an extra folder; a path is checked like the other folder commands.
fn watched_folder_input(folder: Option<String>) -> Result<Option<String>, MailError> {
    let Some(path) = folder else {
        return Ok(None);
    };
    folder_path_input(&path)?;
    Ok((!path.eq_ignore_ascii_case("INBOX")).then_some(path))
}

fn stop_watchers(runtime: &Runtime, ids: &[String]) {
    if let Ok(mut watchers) = runtime.watchers.lock() {
        for id in ids {
            if let Some(stop) = watchers.remove(id) {
                stop.notify_one();
            }
        }
    }
}

async fn reconcile_watchers(app: &tauri::AppHandle, runtime: &std::sync::Arc<Runtime>) {
    let running: std::collections::HashSet<String> = runtime
        .watchers
        .lock()
        .map(|watchers| watchers.keys().cloned().collect())
        .unwrap_or_default();
    let on = enabled() && !shutdown_started(app);
    // Mail off or shutdown forgets the email that was open in it (T-1610).
    if !on {
        clear_open(&OPEN_MAIL);
    }
    let accounts: Vec<String> = if on {
        match db(|cache| cache.accounts()).await {
            Ok(records) => records.into_iter().map(|record| record.id).collect(),
            // The store is busy: change nothing this round.
            Err(_) => return,
        }
    } else {
        Vec::new()
    };
    let blocked: std::collections::HashSet<String> = runtime
        .sign_in_failed
        .lock()
        .map(|set| set.clone())
        .unwrap_or_default();
    let (start, stop) = watcher_plan(on, &running, &accounts, &blocked);
    stop_watchers(runtime, &stop);
    for id in start {
        let _ = start_watcher(app, runtime, &id, false);
    }
    // The extra watchers follow the open folders (T-408): they wait while Mail is
    // off, a private window is in front or shutdown started, and resume after.
    let may_watch = on && !crate::private_window::private_in_front();
    let mut extra: std::collections::HashSet<String> = runtime
        .folder_watchers
        .lock()
        .map(|watches| watches.keys().cloned().collect())
        .unwrap_or_default();
    extra.extend(accounts.iter().cloned());
    for id in &extra {
        apply_folder_watch(app, runtime, id, may_watch && accounts.contains(id));
    }
    if on {
        if let Ok(mut open) = runtime.open_folders.lock() {
            open.retain(|id, _| accounts.contains(id));
        }
    }
    // An idle cached connection gets a NOOP so the server keeps it (T-406). Each
    // account runs on its own task, so a slow server never holds up the watchers.
    if on && !crate::private_window::private_in_front() {
        for id in accounts {
            let runtime = runtime.clone();
            tauri::async_runtime::spawn(async move {
                runtime.engine.keep_alive(&id).await;
            });
        }
    }
}

/// Keeps one inbox watcher per account while Mail is on, independent of any
/// open frame: starts them at launch, when an account appears or Mail is
/// switched on, and stops them all when Mail is switched off and at shutdown.
pub(crate) fn install(app: &tauri::AppHandle) {
    scheduled::install(app);
    snooze::install(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // The shell and the first page come first, as the calendar's reminders do
        // (T-416). Shutdown during the delay starts nothing.
        if crate::calendar::wait_unless(WATCH_START_DELAY, || shutdown_started(&app)).await {
            return;
        }
        let runtime = runtime();
        loop {
            reconcile_watchers(&app, &runtime).await;
            if shutdown_started(&app) {
                break;
            }
            tokio::time::sleep(WATCH_RECONCILE).await;
        }
    });
}

// ---------------------------------------------------------------------------
// Autoconfig over HTTPS
// ---------------------------------------------------------------------------

type Lookup = fn(&str) -> std::io::Result<Vec<std::net::SocketAddr>>;

fn system_lookup(host: &str) -> std::io::Result<Vec<std::net::SocketAddr>> {
    std::net::ToSocketAddrs::to_socket_addrs(&(host, 0)).map(Iterator::collect)
}

const LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);

/// HTTPS fetcher for public targets: each hop is resolved and checked locally
/// before connecting, direct connections are pinned to the checked addresses,
/// the system proxy is used when set, and requests carry no cookies or referrer
/// over `https:` only.
struct PublicHttps {
    timeout: Duration,
    connect_timeout: Duration,
    lookup: Lookup,
    proxy: Option<String>,
}

impl PublicHttps {
    fn new(timeout: Duration, connect_timeout: Duration) -> Self {
        Self {
            timeout,
            connect_timeout,
            lookup: system_lookup,
            proxy: None,
        }
    }

    #[cfg(test)]
    fn with(lookup: Lookup, proxy: String) -> Self {
        Self {
            timeout: Duration::from_secs(8),
            connect_timeout: Duration::from_secs(8),
            lookup,
            proxy: Some(proxy),
        }
    }

    fn client(
        &self,
        url: &reqwest::Url,
        pinned: &[std::net::SocketAddr],
    ) -> Result<reqwest::Client, MailError> {
        let mut builder = reqwest::Client::builder()
            .user_agent("Zephium")
            .https_only(true)
            .referer(false)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .pool_max_idle_per_host(0)
            .connect_timeout(self.connect_timeout)
            .timeout(self.timeout);
        if let Some(domain) = url.domain() {
            builder = builder.resolve_to_addrs(domain, pinned);
        }
        if let Some(proxy) = &self.proxy {
            builder = builder
                .proxy(reqwest::Proxy::all(proxy.as_str()).map_err(|_| MailError::Internal)?);
        }
        builder.build().map_err(|_| MailError::Internal)
    }

    async fn get(
        &self,
        raw: &str,
        accept: Option<&'static str>,
    ) -> Result<reqwest::Response, MailError> {
        let mut url = remote_images::check_url(raw)?;
        for followed in 0..=remote_images::MAX_REMOTE_REDIRECTS {
            let target = url.clone();
            let lookup = self.lookup;
            let pinned = tokio::time::timeout(
                LOOKUP_TIMEOUT,
                tokio::task::spawn_blocking(move || {
                    remote_images::checked_addresses(&target, lookup)
                }),
            )
            .await
            .map_err(|_| MailError::Timeout)?
            .map_err(|_| MailError::Internal)??;
            let client = self.client(&url, &pinned)?;
            let mut req = client.get(url.clone());
            if let Some(accept) = accept {
                req = req.header("accept", accept);
            }
            let response = req.send().await.map_err(|error| {
                if error.is_timeout() {
                    MailError::Timeout
                } else {
                    MailError::Offline
                }
            })?;
            if !response.status().is_redirection() {
                return Ok(response);
            }
            url = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|location| remote_images::next_hop(followed, &url, location))
                .ok_or(MailError::NotFound)?;
        }
        Err(MailError::NotFound)
    }
}

struct HttpsFetcher(PublicHttps);

impl HttpsFetcher {
    fn new() -> Self {
        Self(PublicHttps::new(
            Duration::from_secs(8),
            Duration::from_secs(8),
        ))
    }
}

impl ConfigFetcher for HttpsFetcher {
    fn fetch<'a>(&'a self, url: &'a str) -> BoxFuture<'a, Result<Vec<u8>, MailError>> {
        Box::pin(async move {
            let mut response = self.0.get(url, None).await?;
            if !response.status().is_success()
                || remote_images::check_url(response.url().as_str()).is_err()
            {
                return Err(MailError::NotFound);
            }
            if response
                .content_length()
                .is_some_and(|length| length > MAX_AUTOCONFIG_BYTES as u64)
            {
                return Err(MailError::TooLarge);
            }
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| MailError::Offline)? {
                if body.len() + chunk.len() > MAX_AUTOCONFIG_BYTES {
                    return Err(MailError::TooLarge);
                }
                body.extend_from_slice(&chunk);
            }
            Ok(body)
        })
    }
}

// ---------------------------------------------------------------------------
// Remote images over HTTPS
// ---------------------------------------------------------------------------

/// Fetches remote images: no cookies, no referrer, `https` only, every hop
/// checked against public addresses before connecting directly or through the
/// system proxy, with a bounded number of redirects.
struct ReqwestImages(PublicHttps);

impl ReqwestImages {
    fn new() -> Self {
        Self(PublicHttps::new(
            remote_images::REMOTE_IMAGE_TIMEOUT,
            Duration::from_secs(6),
        ))
    }
}

impl ImageFetcher for ReqwestImages {
    fn fetch<'a>(
        &'a self,
        url: &'a reqwest::Url,
        max_bytes: usize,
    ) -> BoxFuture<'a, Result<FetchedImage, MailError>> {
        Box::pin(async move {
            let mut response = self
                .0
                .get(
                    url.as_str(),
                    Some("image/png,image/jpeg,image/gif,image/webp,image/*,*/*;q=0.8"),
                )
                .await?;
            if !response.status().is_success()
                || remote_images::check_url(response.url().as_str()).is_err()
            {
                return Err(MailError::NotFound);
            }
            if response
                .content_length()
                .is_some_and(|length| length > max_bytes as u64)
            {
                return Err(MailError::TooLarge);
            }
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| MailError::Offline)? {
                if bytes.len() + chunk.len() > max_bytes {
                    return Err(MailError::TooLarge);
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(FetchedImage {
                content_type,
                bytes,
            })
        })
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// Looks up server settings for an address.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_autoconfig(
    caller: WebviewWindow,
    email: String,
) -> Reply<MailAutoconfigV1> {
    let _permit = gate(&caller, "mail_autoconfig")?;
    let fetcher = HttpsFetcher::new();
    let found = autoconfig::discover(email.trim(), &fetcher).await;
    log("autoconfig", found.is_ok());
    Ok(match found? {
        Autoconfig::Found {
            imap,
            smtp,
            username,
            provider,
            source,
        } => MailAutoconfigV1 {
            found: true,
            imap: Some(endpoint_out(&imap)),
            smtp: Some(endpoint_out(&smtp)),
            username: Some(username),
            provider,
            source: Some(match source {
                AutoconfigSource::Ispdb => MailAutoconfigSourceV1::Ispdb,
                AutoconfigSource::ProviderSubdomain => MailAutoconfigSourceV1::ProviderSubdomain,
                AutoconfigSource::WellKnown => MailAutoconfigSourceV1::WellKnown,
            }),
        },
        Autoconfig::Manual => {
            if let Some((_, domain)) = email.trim().rsplit_once('@') {
                if let Some((imap, smtp)) = autoconfig::probe_domain_endpoints(domain).await {
                    return Ok(MailAutoconfigV1 {
                        found: true,
                        imap: Some(endpoint_out(&imap)),
                        smtp: Some(endpoint_out(&smtp)),
                        username: Some(email.trim().to_owned()),
                        provider: Some(domain.to_owned()),
                        source: Some(MailAutoconfigSourceV1::ProviderSubdomain),
                    });
                }
            }
            MailAutoconfigV1 {
                found: false,
                imap: None,
                smtp: None,
                username: None,
                provider: None,
                source: None,
            }
        }
    })
}

/// The auth kind a sign-in handle stands for, without consuming it.
fn auth_from_grant(handle: &str) -> Result<AuthKind, MailError> {
    let config = oauth::grant_config(handle, Purpose::Mail).ok_or(MailError::InvalidInput)?;
    Ok(AuthKind::Oauth {
        provider: config.provider,
        client_id: config.client_id,
        tenant: config.tenant,
    })
}

/// A new sign-in fits an OAuth account that exists (T-779): the provider is
/// the account's, and an address the provider named is the account's own
/// (letter case aside). A sign-in that named no address is judged by the
/// provider alone, as when the account was added.
fn regrant_fits(
    current: &Account,
    provider: zephium_oauth::provider::Provider,
    signed_in: Option<&str>,
) -> bool {
    let AuthKind::Oauth {
        provider: own_provider,
        ..
    } = &current.auth
    else {
        return false;
    };
    *own_provider == provider
        && signed_in.is_none_or(|email| email.trim().eq_ignore_ascii_case(current.email.trim()))
}

fn account_from_new(input: &MailNewAccountV1, id: String, auth: AuthKind) -> Account {
    let email = input.email.trim().to_owned();
    Account {
        id,
        display_name: input.display_name.trim().to_owned(),
        // XOAUTH2 names the mailbox by its address.
        username: if auth == AuthKind::Password {
            input.username.trim().to_owned()
        } else {
            email.clone()
        },
        email,
        imap: endpoint_in(&input.imap),
        smtp: endpoint_in(&input.smtp),
        colour: input.colour.clone(),
        signature: input.signature.clone(),
        save_sent_copy: input.save_sent_copy,
        auth,
    }
}

/// Connects to both servers with the typed password, storing nothing.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_test_account(
    caller: WebviewWindow,
    account: MailNewAccountV1,
) -> Reply<MailTestV1> {
    let _permit = gate(&caller, "mail_test_account")?;
    let result = async {
        match &account.oauth_grant {
            Some(handle) => {
                let auth = auth_from_grant(handle)?;
                let candidate = account_from_new(&account, "test".to_owned(), auth);
                let (_, token) =
                    oauth::peek_grant(handle, Purpose::Mail).ok_or(MailError::InvalidInput)?;
                runtime()
                    .engine
                    .test_credential(&candidate, &Credential::Bearer(token))
                    .await
            }
            None => {
                let candidate = account_from_new(&account, "test".to_owned(), AuthKind::Password);
                runtime()
                    .engine
                    .test_account(&candidate, &account.password)
                    .await
            }
        }
    }
    .await;
    log("test_account", result.is_ok());
    let report = result?;
    Ok(MailTestV1 {
        imap: report.imap.map(Into::into),
        smtp: report.smtp.map(Into::into),
    })
}

/// Adds an account. The password goes to the OS vault and is wiped here.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_add_account(
    caller: WebviewWindow,
    account: MailNewAccountV1,
) -> Reply<MailAccountV1> {
    let _permit = gate(&caller, "mail_add_account")?;
    let app = caller.app_handle().clone();
    let outcome = add_account(&app, &account).await;
    log("add_account", outcome.is_ok());
    outcome
        .map(|account| account_out(&account))
        .map_err(Into::into)
}

/// Whether `email` equals one of the `existing` addresses, ignoring ASCII case
/// and surrounding spaces (T-973).
fn address_taken<'a>(existing: impl IntoIterator<Item = &'a str>, email: &str) -> bool {
    let wanted = email.trim();
    existing
        .into_iter()
        .any(|have| have.trim().eq_ignore_ascii_case(wanted))
}

async fn add_account(
    app: &tauri::AppHandle,
    input: &MailNewAccountV1,
) -> Result<Account, MailError> {
    let auth = match &input.oauth_grant {
        Some(handle) => auth_from_grant(handle)?,
        None => AuthKind::Password,
    };
    let account = account_from_new(
        input,
        new_account_id().map_err(|_| MailError::Internal)?,
        auth,
    );
    account.validate()?;
    let existing = db(|cache| cache.accounts()).await?;
    if existing.len() >= MAX_ACCOUNTS {
        return Err(MailError::Busy);
    }
    if address_taken(existing.iter().map(|a| a.email.as_str()), &account.email) {
        return Err(MailError::AlreadyAdded);
    }
    let vault = OsVault;
    match &input.oauth_grant {
        Some(handle) => {
            // The refresh token goes straight to the OS vault.
            let grant =
                oauth::take_grant_for(handle, Purpose::Mail).ok_or(MailError::InvalidInput)?;
            oauth::token_manager().adopt(&account.id, &grant).await?;
            if !set_auth(&account.id, Some(account.auth.clone())) {
                let _ = oauth::token_manager().sign_out(&account.id).await;
                return Err(MailError::Busy);
            }
        }
        None => vault.set(&account.id, &input.password)?,
    }
    let record = account_record(&account);
    let saved = db(move |cache| cache.save_account(&record)).await;
    if !matches!(saved, Ok(true)) {
        let _ = vault.remove(&account.id);
        if input.oauth_grant.is_some() {
            let _ = oauth::token_manager().sign_out(&account.id).await;
            set_auth(&account.id, None);
        }
        return Err(saved.err().unwrap_or(MailError::Busy));
    }
    emit(
        app,
        &MailChanged {
            account: account.id.clone(),
            kind: MailChangeKindV1::Accounts,
            folder: None,
            unread: 0,
            new_messages: 0,
        },
    );
    let _ = start_watcher(app, &runtime(), &account.id, false);
    Ok(account)
}

/// Changes an account; a password, when given, replaces the stored one.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_update_account(
    caller: WebviewWindow,
    update: MailAccountUpdateV1,
) -> Reply<MailAccountV1> {
    let _permit = gate(&caller, "mail_update_account")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        let current = load_account(&update.id).await?;
        // A grant re-signs an OAuth account in; a password belongs to a
        // password account. Never both, never the wrong kind.
        let oauth_account = matches!(current.auth, AuthKind::Oauth { .. });
        if (update.oauth_grant.is_some() && !oauth_account)
            || (update.password.is_some() && (oauth_account || update.oauth_grant.is_some()))
        {
            return Err(MailError::InvalidInput);
        }
        // A new sign-in must be this account's (T-779): same provider, and
        // the address the provider named, when it named one.
        if let Some(handle) = &update.oauth_grant {
            let (provider, signed_in) =
                oauth::grant_identity(handle, Purpose::Mail).ok_or(MailError::InvalidInput)?;
            if !regrant_fits(&current, provider, signed_in.as_deref()) {
                return Err(MailError::InvalidInput);
            }
        }
        let auth = match &update.oauth_grant {
            Some(handle) => auth_from_grant(handle)?,
            None => current.auth.clone(),
        };
        let account = Account {
            id: update.id.clone(),
            display_name: update.display_name.trim().to_owned(),
            email: update.email.trim().to_owned(),
            imap: endpoint_in(&update.imap),
            smtp: endpoint_in(&update.smtp),
            username: update.username.trim().to_owned(),
            colour: update.colour.clone(),
            signature: update.signature.clone(),
            save_sent_copy: update.save_sent_copy,
            auth,
        };
        let account = Account {
            // XOAUTH2 names the mailbox by its address.
            username: if oauth_account {
                account.email.clone()
            } else {
                account.username.clone()
            },
            ..account
        };
        account.validate()?;
        if let Some(list) = &update.aliases {
            mail::clean_aliases(&account.email, list)?;
        }
        if let Some(handle) = &update.oauth_grant {
            let grant =
                oauth::take_grant_for(handle, Purpose::Mail).ok_or(MailError::InvalidInput)?;
            oauth::token_manager().adopt(&account.id, &grant).await?;
            if !set_auth(&account.id, Some(account.auth.clone())) {
                return Err(MailError::Busy);
            }
        }
        if let Some(password) = &update.password {
            OsVault.set(&account.id, password)?;
        }
        let record = account_record(&account);
        if !db(move |cache| cache.save_account(&record)).await? {
            return Err(MailError::Busy);
        }
        if let Some(list) = &update.aliases {
            store_aliases(&account, list)?;
        }
        if let Some(format) = update.signature_format {
            if !store_signature_format(&account.id, Some(format)) {
                return Err(MailError::Busy);
            }
        }
        // Server settings or the password may have changed: start clean.
        runtime().engine.forget(&account.id).await;
        // The watcher holds its own connection: restart it on the new settings.
        let _ = start_watcher(&app, &runtime(), &account.id, true);
        emit(
            &app,
            &MailChanged {
                account: account.id.clone(),
                kind: MailChangeKindV1::Accounts,
                folder: None,
                unread: 0,
                new_messages: 0,
            },
        );
        Ok::<_, MailError>(account)
    }
    .await;
    log("update_account", outcome.is_ok());
    outcome
        .map(|account| account_out(&account))
        .map_err(Into::into)
}

/// Removes an account, its password and everything cached for it.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_remove_account(caller: WebviewWindow, account: String) -> Reply<()> {
    let _permit = gate(&caller, "mail_remove_account")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        if !mail::id_ok(&account) {
            return Err(MailError::InvalidInput);
        }
        let runtime = runtime();
        if let Some(stop) = runtime
            .watchers
            .lock()
            .map_err(|_| MailError::Internal)?
            .remove(&account)
        {
            stop.notify_one();
        }
        // The email open in the removed account is forgotten too (T-1610).
        forget_open_in(&OPEN_MAIL, &account);
        if let Ok(mut failed) = runtime.sign_in_failed.lock() {
            if failed.remove(&account) {
                save_sign_in_failed(&failed);
            }
        }
        runtime.engine.forget(&account).await;
        OsVault.remove(&account)?;
        oauth::token_manager().sign_out(&account).await?;
        set_auth(&account, None);
        // Forget its signature format (best effort).
        store_signature_format(&account, None);
        {
            // Forget its aliases (best effort).
            use zephium_core::ports::store::Store;
            let _guard = ALIASES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let mut map = alias_map();
            if map.remove(&account).is_some() {
                if let (Ok(json), Some(store)) = (serde_json::to_string(&map), APP_STORE.get()) {
                    let _ = store.set_app_setting(SETTING_ALIASES.to_owned(), json);
                }
            }
        }
        {
            // Forget its place in the order (best effort).
            let _guard = ORDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let order = account_order();
            if order.contains(&account) {
                let kept: Vec<String> = order.into_iter().filter(|id| *id != account).collect();
                store_account_order(&kept);
            }
        }
        let id = account.clone();
        if !db(move |cache| cache.remove_account(&id)).await? {
            return Err(MailError::NotFound);
        }
        // Forget its send-without-asking switch (best effort).
        forget_auto_send(&account);
        emit(
            &app,
            &MailChanged {
                account,
                kind: MailChangeKindV1::Accounts,
                folder: None,
                unread: 0,
                new_messages: 0,
            },
        );
        Ok(())
    }
    .await;
    log("remove_account", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The accounts in the person's order (`mail.account_order`), then any
/// others in the order they were added. No secrets.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_accounts(caller: WebviewWindow) -> Reply<Vec<MailAccountV1>> {
    let _permit = gate(&caller, "mail_accounts")?;
    let records = db(|cache| cache.accounts()).await?;
    let accounts: Vec<MailAccountV1> = records
        .into_iter()
        .filter_map(account_from_record)
        .map(|account| account_out(&account))
        .collect();
    Ok(apply_order(accounts, &account_order(), |account| {
        &account.id
    }))
}

/// Saves the order the person arranged the accounts in. Unknown ids are
/// harmless (ignored when reading); malformed ones are refused.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_set_account_order(caller: WebviewWindow, order: Vec<String>) -> Reply<()> {
    let _permit = gate(&caller, "mail_set_account_order")?;
    let outcome = async {
        let order = clean_order(order)?;
        let _guard = ORDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if store_account_order(&order) {
            Ok(())
        } else {
            Err(MailError::Busy)
        }
    }
    .await;
    log("set_account_order", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Folders from the local cache; reads the server only when nothing is cached.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_folders(
    caller: WebviewWindow,
    account: String,
) -> Reply<Vec<MailFolderV1>> {
    let _permit = gate(&caller, "mail_folders")?;
    let started = std::time::Instant::now();
    let app = caller.app_handle().clone();
    let outcome = async {
        let account = load_account(&account).await?;
        let runtime = runtime();
        let id = account.id.clone();
        let cached = db(move |cache| cache.folders(&id)).await?;
        if !cached.is_empty() {
            let mut folders: Vec<MailFolderV1> = cached.iter().map(folder_from_record).collect();
            runtime.pending_counts.mark(&account.id, &mut folders);
            return Ok(folders);
        }
        let live = refresh_folders(&app, &runtime, &account).await?;
        // The list comes first; label counts follow by event (T-404).
        spawn_label_counts(&app, &runtime, &account, &live);
        Ok::<_, MailError>(live.iter().map(folder_out).collect())
    }
    .await;
    log_ms("folders", outcome.is_ok(), started);
    outcome.map_err(Into::into)
}

/// Refreshes folders and counts from the server and announces changes.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_sync(caller: WebviewWindow, account: String) -> Reply<Vec<MailFolderV1>> {
    let _permit = gate(&caller, "mail_sync")?;
    let started = std::time::Instant::now();
    let app = caller.app_handle().clone();
    let outcome = async {
        let account = load_account(&account).await?;
        let runtime = runtime();
        let live = refresh_folders(&app, &runtime, &account).await?;
        // The server accepted the sign-in: the person's refresh also revives a
        // watcher that had stopped on a refusal.
        set_sign_in_failed(&app, &runtime, &account.id, false);
        let _ = start_watcher(&app, &runtime, &account.id, false);
        // The list comes first; label counts follow by event (T-404).
        spawn_label_counts(&app, &runtime, &account, &live);
        Ok::<_, MailError>(live.iter().map(folder_out).collect())
    }
    .await;
    log_ms("sync", outcome.is_ok(), started);
    outcome.map_err(Into::into)
}

/// Reads the previews `read` came without in the background, then has the
/// frame read the folder again: that read finds them in memory. One read per
/// folder at a time.
fn spawn_previews(
    app: &tauri::AppHandle,
    account: &Account,
    folder: &str,
    read: &zephium_mail::imap::ListRead,
) {
    let Some(validity) = read.page.uid_validity.filter(|_| !read.bare.is_empty()) else {
        return;
    };
    let runtime = runtime();
    let key = (account.id.clone(), folder.to_owned());
    if !runtime
        .pending_previews
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key.clone())
    {
        return;
    }
    // The same UIDs asked again soon after a fill that found text are read
    // as usual, but send no second event (T-1609).
    let mut asked = read.bare.clone();
    asked.sort_unstable();
    let repeat = previews_repeat(
        &runtime.last_fills.lock().unwrap_or_else(|e| e.into_inner()),
        &key,
        &asked,
        std::time::Instant::now(),
    );
    let (app, account, uids) = (app.clone(), account.clone(), read.bare.clone());
    tauri::async_runtime::spawn(async move {
        let started = std::time::Instant::now();
        let folder = key.1.as_str();
        let admit = || {
            !shutdown_started(&app)
                && admission(crate::private_window::private_in_front(), enabled()).is_ok()
        };
        let fill = runtime
            .engine
            .fill_previews(&account, folder, validity, &uids, admit)
            .await;
        // Recorded before the folder leaves `pending_previews`, so a read that
        // comes next sees this fill.
        if fill.with_text > 0 {
            remember_fill(
                &mut runtime.last_fills.lock().unwrap_or_else(|e| e.into_inner()),
                key.clone(),
                asked,
                std::time::Instant::now(),
            );
        }
        runtime
            .pending_previews
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        write_diagnostic(format_args!(
            "{}",
            previews_line(
                account_kind(&account.auth),
                uids.len(),
                fill,
                started.elapsed().as_millis()
            )
        ));
        // Without a text there is nothing new to show, and no event means a
        // list can never go round in circles over a preview that stays empty.
        if fill.with_text == 0 {
            return;
        }
        // The same UIDs again within the window: the previews are loaded, but
        // the list is not read again (T-1609).
        if repeat {
            write_diagnostic(format_args!("{}", previews_repeated_line(uids.len())));
            return;
        }
        let (id, path) = (account.id.clone(), key.1.clone());
        let unread = db(move |cache| cache.folders(&id))
            .await
            .unwrap_or_default()
            .iter()
            .find(|record| record.path == path)
            .map_or(0, |record| record.unread);
        // `NewMail` with no new messages: the list is read again, no alert.
        emit(
            &app,
            &MailChanged {
                account: account.id.clone(),
                kind: MailChangeKindV1::NewMail,
                folder: Some(key.1.clone()),
                unread,
                new_messages: 0,
            },
        );
    });
}

/// Puts the previews known in memory into rows read from the saved mail,
/// which never holds them.
fn with_known_snippets(
    mut rows: Vec<MailMessageRecord>,
    known: &HashMap<u32, String>,
) -> Vec<MailMessageRecord> {
    for row in rows.iter_mut().filter(|row| row.snippet.is_empty()) {
        if let Some(snippet) = known.get(&row.uid) {
            row.snippet.clone_from(snippet);
        }
    }
    rows
}

/// One page of headers from the server, saved in the cache and pruned of
/// expunged messages. New rows of the first page come without their preview
/// (T-1206). The flag says whether saving worked.
async fn read_server_page(
    account: &Account,
    folder: &str,
    before_uid: Option<u32>,
    limit: u32,
) -> Result<(zephium_mail::imap::ListRead, bool), MailError> {
    let (read, timings) = runtime()
        .engine
        .list_page(account, folder, before_uid, limit)
        .await?;
    write_diagnostic(format_args!(
        "{}",
        phase_diagnostic_line(account_kind(&account.auth), timings)
    ));
    let live = &read.page;
    let rows: Vec<MailMessageRecord> = live.messages.iter().filter_map(message_record).collect();
    let (id, path, validity) = (account.id.clone(), folder.to_owned(), live.uid_validity);
    let present: Vec<u32> = rows.iter().map(|row| row.uid).collect();
    let range = answered_range(&present, before_uid, live.next_before, live.total);
    // The cache is an aid; failing to fill it never fails the read.
    let stored = db(move |cache| {
        cache.store_headers(&id, &path, validity, &rows)?;
        if let Some((low, high)) = range {
            cache.prune_expunged(&id, &path, low, high, &present)?;
        }
        Ok(())
    })
    .await
    .is_ok();
    Ok((read, stored))
}

/// A page of headers, newest first. Falls back to the cache while offline.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_messages(
    caller: WebviewWindow,
    account: String,
    folder: String,
    page: MailPageRequestV1,
) -> Reply<MailPageV1> {
    let _permit = gate(&caller, "mail_messages")?;
    let started = std::time::Instant::now();
    let outcome = async {
        let account = load_account(&account).await?;
        let limit = page.limit.clamp(1, MAX_PAGE);
        match read_server_page(&account, &folder, page.before_uid, limit).await {
            Ok((read, _stored)) => {
                let app = caller.app_handle();
                // The server answered this account: a mark left by a refusal is
                // out of date, and new mail is watched for again (T-1259).
                if is_sign_in_failed(&account.id) {
                    let runtime = runtime();
                    set_sign_in_failed(app, &runtime, &account.id, false);
                    let _ = start_watcher(app, &runtime, &account.id, false);
                }
                spawn_previews(app, &account, &folder, &read);
                Ok(MailPageV1 {
                    messages: read.page.messages.iter().map(message_out).collect(),
                    next_before: read.page.next_before,
                    total: read.page.total,
                    from_cache: false,
                })
            }
            Err(error) if cache_fallback(error) => {
                let (id, path, before) = (account.id.clone(), folder.clone(), page.before_uid);
                let cached = db(move |cache| cache.cached_headers(&id, &path, before, limit))
                    .await
                    .unwrap_or_default();
                if cached.is_empty() {
                    return Err(error);
                }
                let known = runtime().engine.known_snippets(&account.id, &folder);
                let cached = with_known_snippets(cached, &known);
                let next_before = (cached.len() as u32 >= limit)
                    .then(|| cached.last().map(|row| row.uid))
                    .flatten();
                Ok(MailPageV1 {
                    total: cached.len() as u32,
                    messages: cached
                        .iter()
                        .map(|row| message_out(&header_from_record(row)))
                        .collect(),
                    next_before,
                    from_cache: true,
                })
            }
            Err(error) => Err(error),
        }
    }
    .await;
    log_ms("messages", outcome.is_ok(), started);
    outcome.map_err(Into::into)
}

/// The server could not be reached, or did not answer: the list falls back to
/// the saved mail, marked `from_cache` (the frame's "Offline"). `Busy` is
/// Zephium's own queue (T-777): the server was never asked, so it never
/// reads as offline.
fn cache_fallback(error: MailError) -> bool {
    matches!(
        error,
        MailError::Offline | MailError::Timeout | MailError::Tls
    )
}

/// The UID range one server page answered for completely: from its cursor (or
/// UID 1 at the end of the folder) up to `before_uid`, or without one up to
/// the newest UID it listed. `None` when nothing bounds it.
fn answered_range(
    present: &[u32],
    before_uid: Option<u32>,
    next_before: Option<u32>,
    total: u32,
) -> Option<(u32, u32)> {
    let low = next_before.unwrap_or(1);
    let high = match before_uid {
        Some(before) => before.checked_sub(1)?,
        None if total == 0 => u32::MAX,
        None => present.iter().copied().max()?,
    };
    (low <= high).then_some((low, high))
}

/// Only the server saying it has no such message drops the saved copy; being
/// offline, busy, slow or signed out says nothing about the message.
fn drops_cached(error: &MailError) -> bool {
    matches!(error, MailError::NotFound)
}

fn cached_folder_ok(folder: &str) -> bool {
    !folder.is_empty() && folder.len() <= 256 && !folder.chars().any(char::is_control)
}

fn cached_page_from_rows(cached: &[MailMessageRecord], limit: u32) -> MailPageV1 {
    let next_before = (cached.len() as u32 >= limit)
        .then(|| cached.last().map(|row| row.uid))
        .flatten();
    MailPageV1 {
        total: cached.len() as u32,
        messages: cached
            .iter()
            .map(|row| message_out(&header_from_record(row)))
            .collect(),
        next_before,
        from_cache: true,
    }
}

/// A page of cached headers for one folder, newest first. Never touches IMAP;
/// returns an empty page with `from_cache: true` when nothing is cached yet.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_cached_messages(
    caller: WebviewWindow,
    account: String,
    folder: String,
    page: MailPageRequestV1,
) -> Reply<MailPageV1> {
    let _permit = gate(&caller, "mail_cached_messages")?;
    let started = std::time::Instant::now();
    let outcome = async {
        if !cached_folder_ok(&folder) {
            return Err(MailError::InvalidInput);
        }
        let account = load_account(&account).await?;
        let limit = page.limit.clamp(1, MAX_PAGE);
        let known = runtime().engine.known_snippets(&account.id, &folder);
        let (id, path, before) = (account.id.clone(), folder, page.before_uid);
        let cached = db(move |cache| cache.cached_headers(&id, &path, before, limit))
            .await
            .unwrap_or_default();
        let cached = with_known_snippets(cached, &known);
        Ok::<_, MailError>(cached_page_from_rows(&cached, limit))
    }
    .await;
    log_ms("cached_messages", outcome.is_ok(), started);
    outcome.map_err(Into::into)
}

/// Most saved hits one local search answers. The store caps it at the same 200.
const CACHED_SEARCH_LIMIT: usize = 200;
/// Longest local search query, in characters.
const CACHED_QUERY_CHARS: usize = 256;

/// The scope of a local search: an account id and a folder path when given.
fn cached_scope_input(account: Option<&str>, folder: Option<&str>) -> Result<(), MailError> {
    if account.is_some_and(|id| !mail::id_ok(id)) {
        return Err(MailError::InvalidInput);
    }
    if folder.is_some_and(|path| !cached_folder_ok(path)) {
        return Err(MailError::InvalidInput);
    }
    Ok(())
}

/// The text of a local search: not empty once trimmed, at most 256 characters.
fn cached_query_input(query: &str) -> Result<&str, MailError> {
    if query.chars().count() > CACHED_QUERY_CHARS || query.trim().is_empty() {
        return Err(MailError::InvalidInput);
    }
    Ok(query.trim())
}

/// A search with its operators (T-700), for the local index: the same parse
/// the server search uses, with days as UTC unix seconds.
fn search_filter(query: &str) -> Result<zephium_store::mail_cache::MailSearchFilter, MailError> {
    let parsed = zephium_mail::search_query::parse(query)?;
    // The saved mail keeps no body, only the start of it: body words (T-746)
    // are looked for where free words are.
    let mut text = parsed.text;
    text.extend(parsed.body);
    Ok(zephium_store::mail_cache::MailSearchFilter {
        text,
        from: parsed.from,
        to: parsed.to,
        subject: parsed.subject,
        has_attachment: parsed.has_attachment,
        before: parsed
            .before
            .map(zephium_mail::search_query::Day::unix_start),
        after: parsed
            .after
            .map(zephium_mail::search_query::Day::unix_start),
    })
}

/// The saved hits as one page. A search has no next page, so `next_before` is
/// always empty; the headers are the ones saved on this PC.
fn search_page(hits: &[MailMessageRecord]) -> MailPageV1 {
    let messages: Vec<MailMessageV1> = hits
        .iter()
        .map(|row| message_out(&header_from_record(row)))
        .collect();
    MailPageV1 {
        total: messages.len() as u32,
        messages,
        next_before: None,
        from_cache: true,
    }
}

/// Searches the saved mail only and answers at once, without the server (T-414).
/// `account` and `folder` narrow the search; each row carries only its header,
/// so the frame scopes a search to the one account and folder it shows.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_search_cached(
    caller: WebviewWindow,
    account: Option<String>,
    folder: Option<String>,
    query: String,
) -> Reply<MailPageV1> {
    let _permit = gate(&caller, "mail_search_cached")?;
    let started = std::time::Instant::now();
    let outcome = async {
        cached_scope_input(account.as_deref(), folder.as_deref())?;
        let filter = search_filter(cached_query_input(&query)?)?;
        let hits = db(move |cache| {
            cache.search_cached_filtered(
                account.as_deref(),
                folder.as_deref(),
                &filter,
                CACHED_SEARCH_LIMIT,
            )
        })
        .await?;
        let rows: Vec<MailMessageRecord> = hits.into_iter().map(|hit| hit.message).collect();
        Ok::<_, MailError>(search_page(&rows))
    }
    .await;
    log_ms("search_cached", outcome.is_ok(), started);
    outcome.map_err(Into::into)
}

/// One message with its body. Bodies are cached sealed after the first read.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_message(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uid: u32,
) -> Reply<MailBodyV1> {
    let _permit = gate(&caller, "mail_message")?;
    let started = std::time::Instant::now();
    let outcome = async {
        let account = load_account(&account).await?;
        match read_body(&account, &folder, uid).await {
            Ok(body) => Ok::<_, MailError>(body_out(&body)),
            Err(error) => {
                if drops_cached(&error) {
                    let (id, path) = (account.id.clone(), folder.clone());
                    let dropped = db(move |cache| cache.drop_stale_message(&id, &path, uid)).await;
                    log("stale_dropped", dropped.is_ok());
                    if dropped == Ok(true) {
                        announce_removed(caller.app_handle(), &account.id, &folder);
                    }
                }
                Err(error)
            }
        }
    }
    .await;
    log_ms("message", outcome.is_ok(), started);
    outcome.map_err(Into::into)
}

/// A message body from the cache, or from the server (and then cached sealed).
async fn read_body(account: &Account, folder: &str, uid: u32) -> Result<MessageBody, MailError> {
    let key = cache_key().await;
    if let Some(ref key) = key {
        let (id, path) = (account.id.clone(), folder.to_owned());
        let cached = db(move |cache| {
            let body = cache.cached_sealed_body(&id, &path, uid)?;
            let header = cache
                .cached_headers(&id, &path, uid.checked_add(1), 1)?
                .into_iter()
                .find(|row| row.uid == uid);
            Ok(body.zip(header))
        })
        .await
        .unwrap_or(None);
        if let Some((sealed, header)) = cached {
            if let Some(body) = open_body(
                key,
                &account.id,
                folder,
                uid,
                &header_from_record(&header),
                &sealed,
            ) {
                // A protected message cached before T-712 is opened afresh.
                if !zephium_mail::crypto::mime::looks_protected(&body) {
                    return Ok(body);
                }
            }
        }
    }
    let body = runtime().engine.message(account, folder, uid).await?;
    if body.security.is_some() {
        // Signed or encrypted mail (T-712) is never kept in the body cache:
        // it is checked, or decrypted, on every read.
        crypto::index_if_on(&account.id, folder, uid, &body).await;
        return Ok(body);
    }
    if let Some(ref key) = key {
        if let Some(sealed) = seal_body(key, &account.id, folder, uid, &body) {
            let (id, path) = (account.id.clone(), folder.to_owned());
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0));
            let _ = db(move |cache| cache.store_sealed_body(&id, &path, uid, &sealed, now)).await;
        }
    }
    Ok(body)
}

/// The email the person has open in Mail (T-1610): its account, folder and uid
/// only, in memory. Nothing else of it is kept, and nothing is written to disk.
type OpenRef = (String, String, u32);

static OPEN_MAIL: Mutex<Option<OpenRef>> = Mutex::new(None);

fn clear_open(slot: &Mutex<Option<OpenRef>>) {
    *slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Names the open email, or clears it with `None`. A reference that fails
/// `mail_refs_ok`, has an account id that is not valid or has uid 0 is refused,
/// and the one kept before stays.
fn set_open(
    slot: &Mutex<Option<OpenRef>>,
    reference: Option<&MailRefV1>,
) -> Result<(), MailErrorV1> {
    let Some(reference) = reference else {
        clear_open(slot);
        return Ok(());
    };
    let valid = mail_refs_ok(MailScopeV1::Message, std::slice::from_ref(reference))
        && mail::id_ok(&reference.account)
        && reference.uid != 0;
    if !valid {
        return Err(MailErrorV1::InvalidInput);
    }
    let open = (
        reference.account.clone(),
        reference.folder.clone(),
        reference.uid,
    );
    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(open);
    Ok(())
}

/// Forgets the open email when it is in `account`, which was removed.
fn forget_open_in(slot: &Mutex<Option<OpenRef>>, account: &str) {
    let mut open = slot.lock().unwrap_or_else(|e| e.into_inner());
    if open.as_ref().is_some_and(|(id, _, _)| id == account) {
        *open = None;
    }
}

/// Sets, replaces or clears (`None`) the email open in Mail (T-1610). It passes
/// the same gate as every Mail command: the caller, a private window, Mail on
/// and a free permit. It only names the email; the AI reads it later through
/// `ask_open`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_open_set(
    caller: WebviewWindow,
    reference: Option<MailRefV1>,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_open_set")?;
    let outcome = set_open(&OPEN_MAIL, reference.as_ref());
    log("mail_open_set", outcome.is_ok());
    outcome
}

#[cfg(all(test, feature = "work-product"))]
pub(crate) use ask::ask_text_with;
#[cfg(feature = "work-product")]
pub(crate) use ask::{ask_open, ask_snippets, ask_text};

/// Mail read for the Ask panel (T-501, `docs/fork-mail-ai.md`). Only the
/// page-assist service, built with Work, asks for it.
#[cfg(feature = "work-product")]
mod ask {
    use super::*;

    /// Most messages one AI read names (the Ask contract's `PAGE_ASSIST_MAX_MAIL_REFS`).
    pub(super) const MAX_ASK_REFS: usize = 50;
    /// Longest folder path one AI read names, in bytes.
    const MAX_ASK_FOLDER_BYTES: usize = 256;

    /// The bounded text of the mail the person pointed the Ask panel at. It
    /// passes the same admission as every Mail command: `Private` while a
    /// private window is in front (DEC-008), `Disabled` while Mail is off,
    /// `Busy` when the in-flight limit is reached. The first message of a
    /// message or thread is read in full (cache first); the rest of a thread and
    /// a whole selection give headers only. The text is untrusted mail; the
    /// caller frames it as data. Never logs an address, folder, subject or text.
    pub(crate) async fn ask_text(
        scope: zephium_mail::ask_text::AskScope,
        refs: &[(String, String, u32)],
    ) -> Result<String, MailErrorV1> {
        ask_text_with(
            crate::private_window::private_in_front(),
            enabled(),
            scope,
            refs,
        )
        .await
    }

    pub(crate) async fn ask_text_with(
        private: bool,
        enabled: bool,
        scope: zephium_mail::ask_text::AskScope,
        refs: &[(String, String, u32)],
    ) -> Result<String, MailErrorV1> {
        admission(private, enabled)?;
        // The same short, non-waiting permit as `gate`, so an AI read never
        // starves the other Mail commands.
        let _permit = ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)?;
        let outcome = ask_messages(scope, refs)
            .await
            .map(|messages| zephium_mail::ask_text::build(scope, &messages));
        log("ask_text", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// The email open in Mail for the AI (T-1610): None while a private window is
    /// in front or Mail is off.
    pub(crate) fn ask_open() -> Option<OpenRef> {
        open_if_admitted(
            &OPEN_MAIL,
            crate::private_window::private_in_front(),
            enabled(),
        )
    }

    /// [`ask_open`] over a given slot and a stated private/enabled state, so the
    /// refusals are tested without a window or the setting.
    pub(super) fn open_if_admitted(
        slot: &Mutex<Option<OpenRef>>,
        private: bool,
        enabled: bool,
    ) -> Option<OpenRef> {
        admission(private, enabled).ok()?;
        slot.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Remembered email beginnings for a folder, by UID (T-1617): empty while a
    /// private window is in front or Mail is off. Never asks the server and
    /// writes nothing to disk.
    pub(crate) fn ask_snippets(account: &str, folder: &str) -> HashMap<u32, String> {
        snippets_if_admitted(
            crate::private_window::private_in_front(),
            enabled(),
            account,
            folder,
            |account, folder| runtime().engine.known_snippets(account, folder),
        )
    }

    /// [`ask_snippets`] over a stated private/enabled state and snippet source,
    /// so the refusals are tested without a window, the setting or a runtime.
    pub(super) fn snippets_if_admitted(
        private: bool,
        enabled: bool,
        account: &str,
        folder: &str,
        read: impl FnOnce(&str, &str) -> HashMap<u32, String>,
    ) -> HashMap<u32, String> {
        if admission(private, enabled).is_err() {
            return HashMap::new();
        }
        read(account, folder)
    }

    pub(super) fn ask_refs_ok(
        scope: zephium_mail::ask_text::AskScope,
        refs: &[(String, String, u32)],
    ) -> bool {
        !refs.is_empty()
            && refs.len() <= MAX_ASK_REFS
            && (scope != zephium_mail::ask_text::AskScope::Message || refs.len() == 1)
            && refs.iter().all(|(account, folder, _)| {
                mail::id_ok(account)
                    && !folder.is_empty()
                    && folder.len() <= MAX_ASK_FOLDER_BYTES
                    && !folder.chars().any(char::is_control)
            })
    }

    async fn ask_messages(
        scope: zephium_mail::ask_text::AskScope,
        refs: &[(String, String, u32)],
    ) -> Result<Vec<zephium_mail::ask_text::AskMessage>, MailError> {
        if !ask_refs_ok(scope, refs) {
            return Err(MailError::InvalidInput);
        }
        let mut accounts: HashMap<String, Account> = HashMap::new();
        let mut out = Vec::with_capacity(refs.len());
        for (index, (account_id, folder, uid)) in refs.iter().enumerate() {
            if !accounts.contains_key(account_id) {
                let account = load_account(account_id).await?;
                accounts.insert(account_id.clone(), account);
            }
            let account = accounts.get(account_id).ok_or(MailError::Internal)?;
            if index == 0 && scope != zephium_mail::ask_text::AskScope::Selection {
                let body = read_body(account, folder, *uid).await?;
                let mut message = ask_header(&body.header);
                // Decrypted mail (T-712) never reaches an AI: headers only.
                if !body
                    .security
                    .as_ref()
                    .is_some_and(|security| security.encrypted)
                {
                    message.text = body.text;
                    message.html = body.html;
                }
                out.push(message);
            } else {
                out.push(ask_header(
                    &cached_or_read_header(account, folder, *uid).await?,
                ));
            }
        }
        Ok(out)
    }

    /// A header from the cache, or from the server when it is not cached.
    async fn cached_or_read_header(
        account: &Account,
        folder: &str,
        uid: u32,
    ) -> Result<MessageHeader, MailError> {
        let (id, path) = (account.id.clone(), folder.to_owned());
        let cached = db(move |cache| {
            Ok(cache
                .cached_headers(&id, &path, uid.checked_add(1), 1)?
                .into_iter()
                .find(|row| row.uid == uid))
        })
        .await
        .unwrap_or(None);
        match cached {
            Some(record) => Ok(header_from_record(&record)),
            None => Ok(read_body(account, folder, uid).await?.header),
        }
    }

    /// The few header fields the AI may see: sender, subject and date. Never
    /// To, Cc, Bcc or anything else.
    pub(super) fn ask_header(header: &MessageHeader) -> zephium_mail::ask_text::AskMessage {
        zephium_mail::ask_text::AskMessage {
            from: ask_addresses(&header.from),
            subject: header.subject.clone(),
            date: header.date.map(ask_date).unwrap_or_default(),
            text: None,
            html: None,
        }
    }

    fn ask_addresses(addresses: &[Address]) -> String {
        addresses
            .iter()
            .map(|address| match address.name.as_deref().map(str::trim) {
                Some(name) if !name.is_empty() => format!("{name} <{}>", address.email),
                _ => address.email.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn ask_date(seconds: i64) -> String {
        zephium_calendar::jiff::Timestamp::from_second(seconds)
            .map(|at| at.strftime("%Y-%m-%d %H:%M UTC").to_string())
            .unwrap_or_default()
    }
}

#[cfg(feature = "work-product")]
pub(crate) use ask_tools::{
    ask_account, ask_account_label, ask_enabled, ask_open_compose, ask_organize, ask_search,
    AskHeader, AskOrg,
};

/// What the Ask tool adapters (`assist_tools/mail_*.rs`) may do with Mail
/// (T-562, T-584, T-585). Every function here passes the same admission as the
/// Mail commands: `Private` while a private window is in front (DEC-008),
/// `Disabled` while Mail is off, and the same in-flight limit. Nothing here
/// returns a password, Bcc, raw source or attachment, and nothing logs an
/// address, folder, subject or text. Messages only move, except
/// `AskOrg::DeleteForGood`, which removes messages already in Trash.
#[cfg(feature = "work-product")]
pub(crate) mod ask_tools {
    use super::*;
    use zephium_mail::compose_reply;

    /// Most cached rows one search reads before the unread filter.
    const MAX_SEARCH_SCAN: usize = 200;

    /// One search hit: header fields only (no To, Cc, Bcc or text).
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(crate) struct AskHeader {
        pub(crate) account: String,
        pub(crate) folder: String,
        pub(crate) uid: u32,
        pub(crate) from: String,
        pub(crate) subject: String,
        pub(crate) date: Option<i64>,
        pub(crate) unread: bool,
    }

    /// What an organize call does to the named messages.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(crate) enum AskOrg {
        MarkRead(bool),
        Flag(bool),
        Move(String),
        Archive,
        Trash,
        /// Removes messages that are in Trash for good (T-1406).
        DeleteForGood,
        /// Moves messages to the account's Junk folder (T-1349).
        Junk,
        /// Moves messages from Junk to the Inbox; refused outside Junk (T-1349).
        NotJunk,
        /// Moves messages from Trash to the Inbox; refused outside Trash (T-1349).
        Restore,
    }

    /// Mail is on (the `mail.enabled` setting is not an explicit off).
    pub(crate) fn ask_enabled() -> bool {
        enabled()
    }

    fn live_admission() -> Result<(), MailErrorV1> {
        admission(crate::private_window::private_in_front(), enabled())
    }

    /// The admission plus the short, non-waiting permit of `gate`.
    fn permit() -> Result<tokio::sync::SemaphorePermit<'static>, MailErrorV1> {
        live_admission()?;
        ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)
    }

    /// The invitation of the message `reference` names (T-1173), read, checked
    /// and remembered as `calendar_invitation_parse` does, so its `id` can be
    /// answered. `NotFound` when the mail has none or is encrypted.
    pub(crate) async fn ask_invitation(
        app: &tauri::AppHandle,
        reference: &MailRefV1,
    ) -> Result<zephium_calendar::service::CalendarInvitationV1, MailErrorV1> {
        let (bytes, own, from, message) = {
            let _permit = permit()?;
            if !mail_refs_ok(MailScopeV1::Message, std::slice::from_ref(reference))
                || reference.uid == 0
            {
                return Err(MailErrorV1::InvalidInput);
            }
            let outcome = async {
                let account = load_account(&reference.account).await?;
                let body = read_body(&account, &reference.folder, reference.uid).await?;
                let encrypted = body
                    .security
                    .as_ref()
                    .is_some_and(|security| security.encrypted);
                let part = first_invitation_part(encrypted, &body.invitation_parts())?;
                let bytes =
                    invitation_part(&account.id, &reference.folder, reference.uid, part).await?;
                let mut own = vec![account.email.clone()];
                own.extend(aliases_of(&account));
                let from: Vec<String> = body
                    .header
                    .from
                    .iter()
                    .map(|address| address.email.clone())
                    .collect();
                let message = dkim::CalendarInvitationMessageV1 {
                    account: account.id.clone(),
                    folder: reference.folder.clone(),
                    uid: reference.uid,
                    part,
                };
                Ok::<_, MailError>((bytes, own, from, message))
            }
            .await;
            log("ask_invitation", outcome.is_ok());
            outcome.map_err(MailErrorV1::from)?
        };
        let service = crate::calendar::ask_service(app).map_err(|_| MailErrorV1::Unsupported)?;
        crate::calendar::parse_invitation(&service, &bytes, own, &from, Some(&message))
            .await
            .map_err(|error| match error {
                zephium_calendar::CalendarError::InvalidInput => MailErrorV1::InvalidInput,
                zephium_calendar::CalendarError::TooLarge => MailErrorV1::TooLarge,
                _ => MailErrorV1::Unsupported,
            })
    }

    /// The part to read: the first calendar part of a readable message.
    pub(super) fn first_invitation_part(
        encrypted: bool,
        parts: &[&zephium_mail::model::AttachmentInfo],
    ) -> Result<u32, MailError> {
        parts
            .first()
            .filter(|_| !encrypted)
            .map(|part| part.part)
            .ok_or(MailError::NotFound)
    }

    #[cfg(test)]
    mod invitation_tests {
        use super::*;

        #[test]
        fn an_email_without_a_calendar_part_is_not_found() {
            assert!(matches!(
                first_invitation_part(false, &[]),
                Err(MailError::NotFound)
            ));
        }
    }

    /// Searches the local cache (subject, sender, recipients): no network.
    /// `unread_only` keeps messages without the seen flag.
    pub(crate) async fn ask_search(
        query: &str,
        account: Option<&str>,
        folder: Option<&str>,
        unread_only: bool,
        limit: usize,
    ) -> Result<Vec<AskHeader>, MailErrorV1> {
        let _permit = permit()?;
        let outcome = async {
            if account.is_some_and(|id| !mail::id_ok(id)) {
                return Err(MailError::InvalidInput);
            }
            if let Some(path) = folder {
                folder_path_input(path)?;
            }
            let scan = if unread_only {
                limit.saturating_mul(5).min(MAX_SEARCH_SCAN)
            } else {
                limit
            };
            // With its operators (`from:`, `before:` and so on), as in Mail.
            let filter = search_filter(query)?;
            let (account, folder) = (account.map(str::to_owned), folder.map(str::to_owned));
            let hits = db(move |cache| {
                cache.search_cached_filtered(account.as_deref(), folder.as_deref(), &filter, scan)
            })
            .await?;
            Ok::<_, MailError>(
                hits.into_iter()
                    .filter(|hit| !unread_only || hit.message.flags & FLAG_SEEN == 0)
                    .take(limit)
                    .map(|hit| {
                        let header = header_from_record(&hit.message);
                        AskHeader {
                            account: hit.account_id,
                            folder: hit.folder,
                            uid: hit.message.uid,
                            from: ask::ask_header(&header).from,
                            subject: header.subject,
                            date: header.date,
                            unread: hit.message.flags & FLAG_SEEN == 0,
                        }
                    })
                    .collect(),
            )
        }
        .await;
        log("ask_search", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// Most saved rows one [`ask_match`] reads.
    const MAX_MATCH_SCAN: usize = 5_000;
    /// Rows of one read of the cache, which gives no more at once.
    const MATCH_PAGE: usize = 200;

    /// One email a `match` found (T-1602).
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(crate) struct AskMatched {
        pub(crate) header: AskHeader,
        pub(crate) flagged: bool,
    }

    /// Reads page after page, newest first, until one is not full. `fetch` gets
    /// the exclusive upper bound of the page, `next` the bound of the page after
    /// this row. A row read twice is kept once. True when more rows may follow.
    fn all_pages<C: Copy + PartialEq>(
        mut fetch: impl FnMut(Option<C>) -> CacheResult<Vec<(String, MailMessageRecord)>>,
        next: impl Fn(Option<C>, &MailMessageRecord) -> Option<C>,
    ) -> CacheResult<(Vec<(String, MailMessageRecord)>, bool)> {
        let mut seen = std::collections::HashSet::new();
        let mut rows = Vec::new();
        let mut bound = None;
        for _ in 0..MAX_MATCH_SCAN / MATCH_PAGE {
            let page = fetch(bound)?;
            let full = page.len() >= MATCH_PAGE;
            let after = page.last().and_then(|(_, row)| next(bound, row));
            rows.extend(
                page.into_iter()
                    .filter(|(folder, row)| seen.insert((folder.clone(), row.uid))),
            );
            if !full {
                return Ok((rows, false));
            }
            if after.is_none() || after == bound {
                break;
            }
            bound = after;
        }
        Ok((rows, true))
    }

    /// The bound after a search page that ends with `row`. Emails of the same
    /// second may follow, so that second is read again, once.
    fn next_date(bound: Option<i64>, row: &MailMessageRecord) -> Option<i64> {
        let date = row.date?;
        let again = date.saturating_add(1);
        Some(if bound.is_some_and(|bound| bound <= again) {
            date
        } else {
            again
        })
    }

    /// Every saved email of `account` that matches, for a change of many emails
    /// at once (T-1602): by words as [`ask_search`] finds them, or all of
    /// `folder` after its newest page was read from the server. True when the
    /// search stopped at its bound, so there may be more.
    pub(crate) async fn ask_match(
        query: Option<&str>,
        account: &str,
        folder: Option<&str>,
        unread_only: bool,
    ) -> Result<(Vec<AskMatched>, bool), MailErrorV1> {
        if let (None, Some(path)) = (query, folder) {
            // A server that does not answer leaves the saved mail.
            ask_recent(account, path, None, MAX_ASK_RECENT, false).await?;
        }
        let _permit = permit()?;
        let outcome = async {
            if !mail::id_ok(account) {
                return Err(MailError::InvalidInput);
            }
            if let Some(path) = folder {
                folder_path_input(path)?;
            }
            let filter = query.map(search_filter).transpose()?;
            let (id, path) = (account.to_owned(), folder.map(str::to_owned));
            let (rows, more) = match (filter, path) {
                (Some(filter), path) => {
                    db(move |cache| {
                        all_pages(
                            |bound| {
                                let mut filter = filter.clone();
                                filter.before = bound.or(filter.before);
                                let hits = cache.search_cached_filtered(
                                    Some(&id),
                                    path.as_deref(),
                                    &filter,
                                    MATCH_PAGE,
                                )?;
                                Ok(hits
                                    .into_iter()
                                    .map(|hit| (hit.folder, hit.message))
                                    .collect())
                            },
                            next_date,
                        )
                    })
                    .await?
                }
                (None, Some(path)) => {
                    db(move |cache| {
                        all_pages(
                            |bound| {
                                let rows =
                                    cache.cached_headers(&id, &path, bound, MATCH_PAGE as u32)?;
                                Ok(rows.into_iter().map(|row| (path.clone(), row)).collect())
                            },
                            |_, row| Some(row.uid),
                        )
                    })
                    .await?
                }
                (None, None) => return Err(MailError::InvalidInput),
            };
            let found: Vec<AskMatched> = rows
                .into_iter()
                .filter(|(_, row)| !unread_only || row.flags & FLAG_SEEN == 0)
                .map(|(folder, row)| {
                    let header = header_from_record(&row);
                    AskMatched {
                        header: AskHeader {
                            account: account.to_owned(),
                            folder,
                            uid: row.uid,
                            from: ask::ask_header(&header).from,
                            subject: header.subject,
                            date: header.date,
                            unread: row.flags & FLAG_SEEN == 0,
                        },
                        flagged: row.flags & FLAG_FLAGGED != 0,
                    }
                })
                .collect();
            Ok::<_, MailError>((found, more))
        }
        .await;
        match &outcome {
            // The number only.
            Ok((found, _)) => write_diagnostic(format_args!(
                "mail: command=ask_match ok=true emails={}",
                found.len()
            )),
            Err(_) => log("ask_match", false),
        }
        outcome.map_err(Into::into)
    }

    #[cfg(test)]
    mod match_tests {
        use super::*;

        fn row(uid: u32, date: i64) -> (String, MailMessageRecord) {
            let record = MailMessageRecord {
                uid,
                message_id: None,
                subject: String::new(),
                from_json: "[]".to_owned(),
                to_json: "[]".to_owned(),
                cc_json: "[]".to_owned(),
                date: Some(date),
                flags: 0,
                size: 0,
                has_attachments: false,
                snippet: String::new(),
                in_reply_to: None,
                references_json: "[]".to_owned(),
            };
            ("INBOX".to_owned(), record)
        }

        /// A cache of `rows`, newest first, that gives one page below a date.
        fn read(rows: &[(String, MailMessageRecord)]) -> (usize, bool) {
            let (found, more) = all_pages(
                |bound: Option<i64>| {
                    Ok(rows
                        .iter()
                        .filter(|(_, row)| bound.is_none_or(|bound| row.date < Some(bound)))
                        .take(MATCH_PAGE)
                        .cloned()
                        .collect())
                },
                next_date,
            )
            .unwrap();
            (found.len(), more)
        }

        #[test]
        fn a_match_reads_past_one_page_and_keeps_each_email_once() {
            // Three emails share each second, so pages end inside a second.
            let rows: Vec<_> = (0..730u32)
                .map(|n| row(1_000 - n, 9_000 - i64::from(n / 3)))
                .collect();
            assert_eq!(read(&rows), (730, false));
            assert_eq!(read(&rows[..200]), (200, false));
            assert_eq!(read(&[]), (0, false));
        }

        #[test]
        fn a_match_stops_at_its_bound_and_says_so() {
            let rows: Vec<_> = (0..6_000u32)
                .map(|n| row(10_000 - n, 90_000 - i64::from(n)))
                .collect();
            let (count, more) = read(&rows);
            assert!(more && count <= MAX_MATCH_SCAN && count > 4_900, "{count}");
        }

        #[test]
        fn the_words_of_a_search_keep_their_meaning() {
            let filter = search_filter("from:shop before:2026-12-01").unwrap();
            assert_eq!(filter.from, ["shop"]);
            assert!(filter.text.is_empty() && filter.before.is_some());
        }
    }

    /// Most folders one `ask_folders` call returns.
    const MAX_ASK_FOLDERS: usize = 200;
    /// Most headers one `ask_recent` call returns.
    const MAX_ASK_RECENT: usize = 101;

    /// One folder as an outside app sees it: its path, what it is for, its
    /// message total and its unread count. No name or delimiter.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(crate) struct AskFolder {
        pub(crate) path: String,
        /// `inbox`, `sent`, `drafts`, `trash`, `archive`, `junk`, else `None`.
        pub(crate) role: Option<&'static str>,
        /// The messages in the folder.
        pub(crate) total: Option<u32>,
        pub(crate) unread: Option<u32>,
        /// False while `total` and `unread` are the last saved figures and fresh
        /// ones are still being read in the background (T-404).
        pub(crate) counts_known: bool,
    }

    fn ask_role(text: &str) -> Option<&'static str> {
        match FolderRole::parse(text) {
            FolderRole::Other => None,
            role => Some(role.as_str()),
        }
    }

    /// One saved folder as an outside app sees it. A path still being counted in
    /// the background has `counts_known` false.
    fn ask_folder_of(
        record: &MailFolderRecord,
        pending: &std::collections::HashSet<String>,
    ) -> AskFolder {
        AskFolder {
            path: record.path.clone(),
            role: ask_role(&record.role),
            total: Some(record.total),
            unread: Some(record.unread),
            counts_known: !pending.contains(&record.path),
        }
    }

    /// The admission with a stated private/enabled state, then the short,
    /// non-waiting permit of `gate` (the tests state both).
    fn permit_with(
        private: bool,
        on: bool,
    ) -> Result<tokio::sync::SemaphorePermit<'static>, MailErrorV1> {
        admission(private, on)?;
        ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)
    }

    /// The accounts: id and address, in the person's order. No display name
    /// and no secret. Same source as the `mail_accounts` command.
    pub(crate) async fn ask_accounts() -> Result<Vec<(String, String)>, MailErrorV1> {
        live_admission()?;
        let outcome = async {
            let records = db(|cache| cache.accounts()).await?;
            let accounts: Vec<Account> = records
                .into_iter()
                .filter_map(account_from_record)
                .collect();
            Ok::<_, MailError>(
                apply_order(accounts, &account_order(), |account| &account.id)
                    .into_iter()
                    .map(|account| (account.id, account.email))
                    .collect(),
            )
        }
        .await;
        log("ask_accounts", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// One account as a tool call may name it: id, address and shown name.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(crate) struct AskAccount {
        pub(crate) id: String,
        pub(crate) email: String,
        /// The display name, else the address.
        pub(crate) name: String,
    }

    /// The accounts with their shown names, in the person's order. No secret.
    pub(crate) async fn ask_named_accounts() -> Result<Vec<AskAccount>, MailErrorV1> {
        live_admission()?;
        let outcome = async {
            let records = db(|cache| cache.accounts()).await?;
            let accounts: Vec<Account> = records
                .into_iter()
                .filter_map(account_from_record)
                .collect();
            Ok::<_, MailError>(
                apply_order(accounts, &account_order(), |account| &account.id)
                    .into_iter()
                    .map(|account| AskAccount {
                        name: if account.display_name.trim().is_empty() {
                            account.email.clone()
                        } else {
                            account.display_name
                        },
                        id: account.id,
                        email: account.email,
                    })
                    .collect(),
            )
        }
        .await;
        log("ask_named_accounts", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// The saved folder list of one account (at most 200 selectable folders):
    /// no network, so an account never opened yet answers an empty list.
    pub(crate) async fn ask_folders(account: &str) -> Result<Vec<AskFolder>, MailErrorV1> {
        ask_folders_with(
            crate::private_window::private_in_front(),
            enabled(),
            account,
        )
        .await
    }

    async fn ask_folders_with(
        private: bool,
        on: bool,
        account: &str,
    ) -> Result<Vec<AskFolder>, MailErrorV1> {
        let _permit = permit_with(private, on)?;
        let outcome = async {
            if !mail::id_ok(account) {
                return Err(MailError::InvalidInput);
            }
            let account = load_account(account).await?;
            let id = account.id;
            let pending = runtime()
                .pending_counts
                .lock()
                .get(&id)
                .cloned()
                .unwrap_or_default();
            let cached = db(move |cache| cache.folders(&id)).await?;
            Ok::<_, MailError>(
                cached
                    .iter()
                    .filter(|record| record.selectable)
                    .take(MAX_ASK_FOLDERS)
                    .map(|record| ask_folder_of(record, &pending))
                    .collect(),
            )
        }
        .await;
        log("ask_folders", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// [`ask_folders`] with the counts the server gives now (T-1454): mail that
    /// was moved elsewhere is counted too. Nothing is saved or announced. With
    /// no answer in time, or for a label the listing leaves uncounted, the saved
    /// counts stay.
    pub(crate) async fn ask_folders_counted(account: &str) -> Result<Vec<AskFolder>, MailErrorV1> {
        let mut folders = ask_folders(account).await?;
        if folders.is_empty() {
            return Ok(folders);
        }
        let _permit = permit()?;
        let account = load_account(account).await.map_err(MailErrorV1::from)?;
        let read = tokio::spawn(async move { runtime().engine.folders(&account).await });
        let live = match tokio::time::timeout(ASK_REFRESH_BOUND, read).await {
            Ok(Ok(Ok(live))) => live,
            _ => {
                log("ask_folders_counted", false);
                return Ok(folders);
            }
        };
        take_live_counts(&mut folders, &live);
        log("ask_folders_counted", true);
        Ok(folders)
    }

    /// Puts the counts of a fresh listing into the saved folder list.
    fn take_live_counts(folders: &mut [AskFolder], live: &[mail::Folder]) {
        for folder in folders {
            if let Some(now) = live
                .iter()
                .find(|now| now.counts_known && now.path == folder.path)
            {
                folder.total = Some(now.total);
                folder.unread = Some(now.unread);
                folder.counts_known = true;
            }
        }
    }

    /// The account, folder and page size of `ask_recent`, checked before the
    /// cache is read. The size is clamped to 1..=101.
    fn recent_args(account: &str, folder: &str, limit: usize) -> Result<u32, MailError> {
        if !mail::id_ok(account) {
            return Err(MailError::InvalidInput);
        }
        folder_path_input(folder)?;
        Ok(limit.clamp(1, MAX_ASK_RECENT) as u32)
    }

    /// How long `ask_recent` waits for the server before it answers from the
    /// cache.
    const ASK_REFRESH_BOUND: Duration = Duration::from_secs(8);

    /// The headers of one `ask_recent` call.
    #[derive(Debug, Eq, PartialEq)]
    pub(crate) struct AskRecent {
        pub(crate) headers: Vec<AskHeader>,
        /// The server was not read now, so newer mail may be missing.
        pub(crate) from_cache: bool,
    }

    /// Whether `read` filled the cache within `bound`. It runs as its own
    /// task: a slow read still finishes and fills the cache for the next call.
    async fn refreshed(
        read: impl std::future::Future<Output = Result<bool, MailError>> + Send + 'static,
        bound: Duration,
    ) -> bool {
        matches!(
            tokio::time::timeout(bound, tokio::spawn(read)).await,
            Ok(Ok(Ok(true)))
        )
    }

    /// The newest headers of one folder, newest first. The first page is read
    /// from the server and falls back to the cache; older pages are cached.
    /// `before_uid` pages back, as `mail_cached_messages` does; `unread_only`
    /// keeps messages without the seen flag.
    pub(crate) async fn ask_recent(
        account: &str,
        folder: &str,
        before_uid: Option<u32>,
        limit: usize,
        unread_only: bool,
    ) -> Result<AskRecent, MailErrorV1> {
        ask_recent_with(
            crate::private_window::private_in_front(),
            enabled(),
            (account, folder),
            before_uid,
            limit,
            unread_only,
        )
        .await
    }

    async fn ask_recent_with(
        private: bool,
        on: bool,
        (account, folder): (&str, &str),
        before_uid: Option<u32>,
        limit: usize,
        unread_only: bool,
    ) -> Result<AskRecent, MailErrorV1> {
        let _permit = permit_with(private, on)?;
        let outcome = async {
            let limit = recent_args(account, folder, limit)?;
            let account = load_account(account).await?;
            let scan = if unread_only {
                limit.saturating_mul(5).min(MAX_SEARCH_SCAN as u32)
            } else {
                limit
            };
            let fresh = before_uid.is_none() && {
                let (account, folder) = (account.clone(), folder.to_owned());
                let read = async move {
                    read_server_page(&account, &folder, None, scan.min(MAX_PAGE))
                        .await
                        .map(|(_, stored)| stored)
                };
                refreshed(read, ASK_REFRESH_BOUND).await
            };
            let (id, path) = (account.id.clone(), folder.to_owned());
            let rows = db(move |cache| cache.cached_headers(&id, &path, before_uid, scan)).await?;
            let headers = rows
                .iter()
                .filter(|row| !unread_only || row.flags & FLAG_SEEN == 0)
                .take(limit as usize)
                .map(|row| {
                    let header = header_from_record(row);
                    AskHeader {
                        account: account.id.clone(),
                        folder: folder.to_owned(),
                        uid: row.uid,
                        from: ask::ask_header(&header).from,
                        subject: header.subject,
                        date: header.date,
                        unread: row.flags & FLAG_SEEN == 0,
                    }
                })
                .collect();
            Ok::<_, MailError>(AskRecent {
                headers,
                from_cache: !fresh,
            })
        }
        .await;
        log("ask_recent", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// The name an account shows (its display name, else its address).
    pub(crate) async fn ask_account_label(id: &str) -> Result<String, MailErrorV1> {
        live_admission()?;
        let outcome = async {
            let account = load_account(id).await?;
            Ok::<_, MailError>(if account.display_name.trim().is_empty() {
                account.email
            } else {
                account.display_name
            })
        }
        .await;
        outcome.map_err(Into::into)
    }

    /// The account a message is sent from: the named one, else the default
    /// account setting, else the first account. Returns its id and address.
    pub(crate) async fn ask_account(
        requested: Option<&str>,
    ) -> Result<(String, String), MailErrorV1> {
        live_admission()?;
        let outcome = async {
            if let Some(id) = requested {
                let account = load_account(id).await?;
                return Ok((account.id, account.email));
            }
            let records = db(|cache| cache.accounts()).await?;
            let accounts: Vec<Account> = records
                .into_iter()
                .filter_map(account_from_record)
                .collect();
            let mut accounts = apply_order(accounts, &account_order(), |account| &account.id);
            let preferred = {
                use zephium_core::ports::store::Store;
                APP_STORE
                    .get()
                    .and_then(|store| store.app_setting("mail.default_account"))
            };
            let chosen = preferred
                .as_deref()
                .and_then(|id| accounts.iter().position(|account| account.id == id))
                .unwrap_or(0);
            if accounts.is_empty() {
                return Err(MailError::NotFound);
            }
            let account = accounts.swap_remove(chosen);
            Ok::<_, MailError>((account.id, account.email))
        }
        .await;
        outcome.map_err(Into::into)
    }

    /// The folder holding `role`, from the cached folder list, else the server.
    async fn role_folder(account: &Account, role: FolderRole) -> Result<Option<String>, MailError> {
        let id = account.id.clone();
        let cached = db(move |cache| cache.folders(&id)).await?;
        if let Some(found) = cached
            .iter()
            .find(|record| FolderRole::parse(&record.role) == role)
        {
            return Ok(Some(found.path.clone()));
        }
        if !cached.is_empty() {
            return Ok(None);
        }
        let live = runtime().engine.folders(account).await?;
        Ok(live
            .into_iter()
            .find(|folder| folder.role == role)
            .map(|folder| folder.path))
    }

    /// Whether a delete in `folder` removes for good: it is the Trash folder, or
    /// the account has none.
    async fn may_delete(account: &Account, folder: &str) -> Result<bool, MailError> {
        let trash = role_folder(account, FolderRole::Trash).await?;
        Ok(trash.is_none_or(|trash| trash == folder))
    }

    /// [`may_delete`] behind the admission of the other wrappers.
    pub(crate) async fn ask_may_delete(account: &str, folder: &str) -> Result<bool, MailErrorV1> {
        let _permit = permit()?;
        let outcome = async {
            let account = load_account(account).await?;
            may_delete(&account, folder).await
        }
        .await;
        outcome.map_err(Into::into)
    }

    /// Marks, flags, moves, archives or trashes messages of one folder. Trash,
    /// Archive and Junk are moves into the account's own role folder; a missing
    /// Trash answers `NoTrash` and a missing Archive or Junk `Unsupported`. Not
    /// junk and restore move back to the Inbox, only from Junk or Trash (T-1349).
    /// A message already in the target folder is refused. A move answers with the target
    /// folder and the numbers the messages have there, as far as their
    /// Message-IDs are known (T-1346).
    pub(crate) async fn ask_organize(
        app: &tauri::AppHandle,
        account: &str,
        folder: &str,
        uids: &[u32],
        action: &AskOrg,
    ) -> Result<Option<(String, Vec<u32>)>, MailErrorV1> {
        let _permit = permit()?;
        let outcome = async {
            folder_path_input(folder)?;
            if uids.is_empty() || uids.len() > ask::MAX_ASK_REFS || uids.contains(&0) {
                return Err(MailError::InvalidInput);
            }
            let account = load_account(account).await?;
            match action {
                AskOrg::MarkRead(on) => set_flag_of(
                    app,
                    &account,
                    folder,
                    uids,
                    (FlagKind::Seen, FLAG_SEEN),
                    *on,
                )
                .await
                .map(|()| None),
                AskOrg::Flag(on) => set_flag_of(
                    app,
                    &account,
                    folder,
                    uids,
                    (FlagKind::Flagged, FLAG_FLAGGED),
                    *on,
                )
                .await
                .map(|()| None),
                AskOrg::Move(destination) => {
                    folder_path_input(destination)?;
                    move_noting(app, &account, folder, uids, destination).await
                }
                AskOrg::Archive => {
                    let target = role_folder(&account, FolderRole::Archive)
                        .await?
                        .ok_or(MailError::Unsupported)?;
                    move_noting(app, &account, folder, uids, &target).await
                }
                AskOrg::Trash => {
                    let target = role_folder(&account, FolderRole::Trash)
                        .await?
                        .ok_or(MailError::NoTrash)?;
                    move_noting(app, &account, folder, uids, &target).await
                }
                AskOrg::Junk => {
                    let target = role_folder(&account, FolderRole::Junk)
                        .await?
                        .ok_or(MailError::Unsupported)?;
                    move_noting(app, &account, folder, uids, &target).await
                }
                AskOrg::NotJunk => {
                    back_to_inbox(app, &account, folder, uids, FolderRole::Junk).await
                }
                AskOrg::Restore => {
                    back_to_inbox(app, &account, folder, uids, FolderRole::Trash).await
                }
                AskOrg::DeleteForGood => {
                    // The engine would move a message outside Trash instead.
                    if !may_delete(&account, folder).await? {
                        return Err(MailError::Unsupported);
                    }
                    runtime()
                        .engine
                        .delete(&account, folder, uids, true)
                        .await?;
                    let (id, path, gone) = (account.id.clone(), folder.to_owned(), uids.to_vec());
                    let _ = db(move |cache| cache.remove_messages(&id, &path, &gone)).await;
                    announce_removed(app, &account.id, folder);
                    recount(app, &account, vec![folder.to_owned()], false);
                    Ok(None)
                }
            }
        }
        .await;
        log("ask_organize", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// [`move_to`], then the numbers the moved messages have in `destination`.
    /// A failed lookup does not fail the move; those cannot be undone.
    async fn move_noting(
        app: &tauri::AppHandle,
        account: &Account,
        folder: &str,
        uids: &[u32],
        destination: &str,
    ) -> Result<Option<(String, Vec<u32>)>, MailError> {
        // Read first: the move takes the messages out of the cache.
        let (id, path, list) = (account.id.clone(), folder.to_owned(), uids.to_vec());
        let ids = db(move |cache| {
            let mut ids = Vec::with_capacity(list.len());
            for uid in list {
                let rows = cache.cached_headers(&id, &path, uid.checked_add(1), 1)?;
                ids.extend(
                    rows.into_iter()
                        .filter(|row| row.uid == uid)
                        .filter_map(|row| row.message_id)
                        .filter_map(|id| zephium_mail::snooze::clean_message_id(&id)),
                );
            }
            Ok(ids)
        })
        .await
        .unwrap_or_default();
        // The moved messages get higher numbers than any message there now.
        let above = if ids.is_empty() {
            None
        } else {
            runtime()
                .engine
                .highest_uid(account, destination)
                .await
                .ok()
        };
        move_to(app, account, folder, uids, destination).await?;
        let places = runtime()
            .engine
            .moved_uids(account, destination, above, &ids)
            .await
            .unwrap_or_default();
        Ok(Some((destination.to_owned(), places)))
    }

    /// Moves messages of `folder` to the Inbox, but only when `folder` is the
    /// account's `from` folder (Junk for not junk, Trash for restore). Any other
    /// folder is refused as an invalid call (T-1349).
    async fn back_to_inbox(
        app: &tauri::AppHandle,
        account: &Account,
        folder: &str,
        uids: &[u32],
        from: FolderRole,
    ) -> Result<Option<(String, Vec<u32>)>, MailError> {
        if role_folder(account, from).await?.as_deref() != Some(folder) {
            return Err(MailError::InvalidInput);
        }
        let inbox = role_folder(account, FolderRole::Inbox)
            .await?
            .ok_or(MailError::Unsupported)?;
        move_noting(app, account, folder, uids, &inbox).await
    }

    /// Undo of a move: `places` of `to` go back to `from`, in parts. Answers how
    /// many came back.
    pub(crate) async fn ask_move_back(
        app: &tauri::AppHandle,
        account: &str,
        from: &str,
        to: &str,
        places: &[u32],
    ) -> usize {
        let Ok(_permit) = permit() else {
            return 0;
        };
        let Ok(account) = load_account(account).await else {
            return 0;
        };
        let mut back = 0;
        for part in places.chunks(ask::MAX_ASK_REFS) {
            if move_to(app, &account, to, part, from).await.is_ok() {
                back += part.len();
            }
        }
        // Counts only: how many of the moved messages came back.
        write_diagnostic(format_args!(
            "mail: command=ask_move_back back={back} of={}",
            places.len()
        ));
        back
    }

    async fn set_flag_of(
        app: &tauri::AppHandle,
        account: &Account,
        folder: &str,
        uids: &[u32],
        (kind, bit): (FlagKind, u8),
        on: bool,
    ) -> Result<(), MailError> {
        runtime()
            .engine
            .set_flag(account, folder, uids, kind, on)
            .await?;
        let (id, path, list) = (account.id.clone(), folder.to_owned(), uids.to_vec());
        let _ = db(move |cache| cache.update_flag_bit(&id, &path, &list, bit, on)).await;
        emit(
            app,
            &MailChanged {
                account: account.id.clone(),
                kind: MailChangeKindV1::Counts,
                folder: Some(folder.to_owned()),
                unread: 0,
                new_messages: 0,
            },
        );
        Ok(())
    }

    async fn move_to(
        app: &tauri::AppHandle,
        account: &Account,
        folder: &str,
        uids: &[u32],
        destination: &str,
    ) -> Result<(), MailError> {
        if destination == folder {
            return Err(MailError::InvalidInput);
        }
        runtime()
            .engine
            .move_messages(account, folder, uids, destination)
            .await?;
        let (id, path, gone) = (account.id.clone(), folder.to_owned(), uids.to_vec());
        let _ = db(move |cache| cache.remove_messages(&id, &path, &gone)).await;
        announce_removed(app, &account.id, folder);
        recount(
            app,
            account,
            vec![folder.to_owned(), destination.to_owned()],
            false,
        );
        Ok(())
    }

    /// The account, source folder and uids of a copy, checked before the cache
    /// is read: 1..=50 refs of one account and one folder, and a clean target
    /// that is not the source.
    fn copy_args(
        refs: &[MailRefV1],
        target_folder: &str,
    ) -> Result<(String, String, Vec<u32>), MailError> {
        if !mail_refs_ok(MailScopeV1::Selection, refs) {
            return Err(MailError::InvalidInput);
        }
        let first = &refs[0];
        if !mail::id_ok(&first.account)
            || refs.iter().any(|reference| {
                reference.uid == 0
                    || reference.account != first.account
                    || reference.folder != first.folder
            })
        {
            return Err(MailError::InvalidInput);
        }
        folder_path_input(&first.folder)?;
        folder_path_input(target_folder)?;
        if target_folder == first.folder {
            return Err(MailError::InvalidInput);
        }
        let uids = refs.iter().map(|reference| reference.uid).collect();
        Ok((first.account.clone(), first.folder.clone(), uids))
    }

    /// Copies messages into another folder of the same account (a label); the
    /// originals stay. The target must be in the saved folder list.
    pub(crate) async fn ask_copy(
        app: &tauri::AppHandle,
        refs: &[MailRefV1],
        target_folder: &str,
    ) -> Result<(), MailErrorV1> {
        let _permit = permit()?;
        let outcome = async {
            let (account, folder, uids) = copy_args(refs, target_folder)?;
            let account = load_account(&account).await?;
            let id = account.id.clone();
            let cached = db(move |cache| cache.folders(&id)).await?;
            if !cached
                .iter()
                .any(|record| record.selectable && record.path == target_folder)
            {
                return Err(MailError::NotFound);
            }
            let runtime = runtime();
            runtime
                .engine
                .copy_messages(&account, &folder, &uids, target_folder)
                .await?;
            let _ = refresh_folders(app, &runtime, &account).await;
            emit(
                app,
                &MailChanged {
                    account: account.id.clone(),
                    kind: MailChangeKindV1::Counts,
                    folder: Some(target_folder.to_owned()),
                    unread: 0,
                    new_messages: 0,
                },
            );
            Ok::<_, MailError>(())
        }
        .await;
        log("ask_copy", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// The folders Gmail keeps for itself. A person cannot create a label there.
    const GMAIL_ROOTS: [&str; 2] = ["[Gmail]/", "[Google Mail]/"];
    /// The names of All Mail under those roots, in English and German. The
    /// server's `\All` attribute is not kept, so the name is all there is.
    const GMAIL_ALL_MAIL: [&str; 2] = ["All Mail", "Alle Nachrichten"];

    fn is_gmail(account: &Account) -> bool {
        account_kind(&account.auth) == "gmail"
            || ["imap.gmail.com", "imap.googlemail.com"]
                .iter()
                .any(|host| account.imap.host.eq_ignore_ascii_case(host))
    }

    /// The All Mail folder to move to when `label` is taken off. `folders` are
    /// the selectable folders with their role. `label` must be one of them,
    /// without a role and not one of Gmail's own (`InvalidInput`); without an
    /// All Mail folder nothing can be done (`Unsupported`).
    fn unlabel_target(label: &str, folders: &[(&str, FolderRole)]) -> Result<String, MailError> {
        let own = |path: &str| GMAIL_ROOTS.iter().any(|root| path.starts_with(root));
        let is_label = !label.eq_ignore_ascii_case("INBOX")
            && !own(label)
            && folders
                .iter()
                .any(|(path, role)| *path == label && *role == FolderRole::Other);
        if !is_label {
            return Err(MailError::InvalidInput);
        }
        folders
            .iter()
            .map(|(path, _)| *path)
            .find(|path| {
                GMAIL_ROOTS.iter().any(|root| {
                    path.strip_prefix(root)
                        .is_some_and(|name| GMAIL_ALL_MAIL.contains(&name))
                })
            })
            .map(str::to_owned)
            .ok_or(MailError::Unsupported)
    }

    /// Takes the Gmail label `label` off messages listed in that folder
    /// (T-1353). They are moved to All Mail, which on Gmail only removes the
    /// label; nothing is removed from the mailbox. Answers like a move, so it
    /// can be undone.
    pub(crate) async fn ask_unlabel(
        app: &tauri::AppHandle,
        account: &str,
        label: &str,
        uids: &[u32],
    ) -> Result<Option<(String, Vec<u32>)>, MailErrorV1> {
        let _permit = permit()?;
        let outcome = async {
            folder_path_input(label)?;
            if uids.is_empty() || uids.len() > ask::MAX_ASK_REFS || uids.contains(&0) {
                return Err(MailError::InvalidInput);
            }
            let account = load_account(account).await?;
            if !is_gmail(&account) {
                return Err(MailError::Unsupported);
            }
            let id = account.id.clone();
            let cached = db(move |cache| cache.folders(&id)).await?;
            let folders: Vec<(&str, FolderRole)> = cached
                .iter()
                .filter(|record| record.selectable)
                .map(|record| (record.path.as_str(), FolderRole::parse(&record.role)))
                .collect();
            let all_mail = unlabel_target(label, &folders)?;
            move_noting(app, &account, label, uids, &all_mail).await
        }
        .await;
        log("ask_unlabel", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    #[cfg(test)]
    mod unlabel_tests {
        use super::*;

        const ALL: &str = "[Gmail]/All Mail";

        #[test]
        fn a_label_goes_to_all_mail_and_nothing_else_does() {
            let folders = [
                ("INBOX", FolderRole::Inbox),
                ("Work", FolderRole::Other),
                ("Work/2026", FolderRole::Other),
                ("Bin", FolderRole::Trash),
                ("[Gmail]/Starred", FolderRole::Other),
                (ALL, FolderRole::Other),
            ];
            for label in ["Work", "Work/2026"] {
                assert_eq!(unlabel_target(label, &folders), Ok(ALL.to_owned()));
            }
            for refused in ["INBOX", "Bin", "[Gmail]/Starred", ALL, "Missing"] {
                assert_eq!(
                    unlabel_target(refused, &folders),
                    Err(MailError::InvalidInput),
                    "{refused}"
                );
            }
        }

        #[test]
        fn without_all_mail_nothing_is_done() {
            let folders = [("Work", FolderRole::Other), ("All Mail", FolderRole::Other)];
            assert_eq!(
                unlabel_target("Work", &folders),
                Err(MailError::Unsupported)
            );
        }
    }

    /// The saved flags of the named messages as `(uid, seen, flagged)`, in the
    /// order of `refs` (no network). A message not in the cache is left out.
    pub(crate) async fn ask_flag_state(
        refs: &[MailRefV1],
    ) -> Result<Vec<(u32, bool, bool)>, MailErrorV1> {
        live_admission()?;
        let outcome =
            async {
                if !mail_refs_ok(MailScopeV1::Selection, refs) {
                    return Err(MailError::InvalidInput);
                }
                let refs = refs.to_vec();
                db(move |cache| {
                    let mut states = Vec::with_capacity(refs.len());
                    for reference in &refs {
                        // `before_uid` is exclusive: the first row is this uid or
                        // an older one.
                        let rows = cache.cached_headers(
                            &reference.account,
                            &reference.folder,
                            reference.uid.checked_add(1),
                            1,
                        )?;
                        states.extend(rows.iter().filter(|row| row.uid == reference.uid).map(
                            |row| {
                                (
                                    row.uid,
                                    row.flags & FLAG_SEEN != 0,
                                    row.flags & FLAG_FLAGGED != 0,
                                )
                            },
                        ));
                    }
                    Ok(states)
                })
                .await
            }
            .await;
        log("ask_flag_state", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// Most recipients (To and Cc together) of one message.
    const MAX_COMPOSE_RECIPIENTS: usize = 20;
    /// Longest text an app writes, in characters.
    const MAX_COMPOSE_BODY_CHARS: usize = 20_000;

    /// What [`ask_compose`] builds. An app names the message it answers; it
    /// never gives thread headers, a Bcc or an attachment.
    #[derive(Clone, Debug)]
    pub(crate) enum AskCompose {
        New {
            to: Vec<String>,
            cc: Vec<String>,
            subject: String,
        },
        Reply {
            reference: MailRefV1,
            all: bool,
        },
        Forward {
            reference: MailRefV1,
            to: Vec<String>,
            cc: Vec<String>,
        },
    }

    impl AskCompose {
        fn reference(&self) -> Option<&MailRefV1> {
            match self {
                Self::New { .. } => None,
                Self::Reply { reference, .. } | Self::Forward { reference, .. } => Some(reference),
            }
        }
    }

    /// Builds a plain-text message without storing or sending it. A reply or
    /// forward is made from the original, which must be in `account`. The text
    /// of an encrypted original never leaves it: a forward is refused and a
    /// reply quotes nothing.
    pub(crate) async fn ask_compose(
        account: &str,
        kind: AskCompose,
        body: &str,
    ) -> Result<Draft, MailErrorV1> {
        ask_compose_with(
            crate::private_window::private_in_front(),
            enabled(),
            account,
            kind,
            body,
        )
        .await
    }

    async fn ask_compose_with(
        private: bool,
        enabled: bool,
        account: &str,
        kind: AskCompose,
        body: &str,
    ) -> Result<Draft, MailErrorV1> {
        admission(private, enabled)?;
        compose_args(account, &kind, body)?;
        let _permit = ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)?;
        let outcome = async {
            let account = load_account(account).await?;
            let original = match kind.reference() {
                Some(reference) => {
                    Some(read_body(&account, &reference.folder, reference.uid).await?)
                }
                None => None,
            };
            let mut own = vec![account.email.clone()];
            own.extend(aliases_of(&account));
            build_draft(kind, original.as_ref(), &own, body)
        }
        .await;
        log("ask_build_draft", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// The limits that need no original, checked before anything is read.
    fn compose_args(account: &str, kind: &AskCompose, body: &str) -> Result<(), MailError> {
        let reference_ok = kind.reference().is_none_or(|reference| {
            mail_refs_ok(MailScopeV1::Message, std::slice::from_ref(reference))
                && reference.account == account
                && reference.uid != 0
        });
        let fields_ok = match kind {
            AskCompose::New { to, cc, subject } => recipients_ok(to, cc) && subject_ok(subject),
            AskCompose::Reply { .. } => true,
            AskCompose::Forward { to, cc, .. } => recipients_ok(to, cc),
        };
        let body_ok = body.chars().count() <= MAX_COMPOSE_BODY_CHARS;
        if mail::id_ok(account) && reference_ok && fields_ok && body_ok {
            Ok(())
        } else {
            Err(MailError::InvalidInput)
        }
    }

    fn recipients_ok(to: &[String], cc: &[String]) -> bool {
        (1..=MAX_COMPOSE_RECIPIENTS).contains(&(to.len() + cc.len()))
            && to.iter().chain(cc).all(|email| mail::email_ok(email))
    }

    fn subject_ok(subject: &str) -> bool {
        subject.chars().count() <= compose_reply::MAX_SUBJECT_CHARS
            && !subject.chars().any(char::is_control)
    }

    fn build_draft(
        kind: AskCompose,
        original: Option<&MessageBody>,
        own: &[String],
        body: &str,
    ) -> Result<Draft, MailError> {
        let plain = |emails: Vec<String>| -> Vec<Address> {
            emails
                .into_iter()
                .map(|email| Address { name: None, email })
                .collect()
        };
        let draft = match kind {
            AskCompose::New { to, cc, subject } => Draft {
                to: plain(to),
                cc: plain(cc),
                subject,
                text: body.to_owned(),
                ..Draft::default()
            },
            AskCompose::Reply { all, .. } => {
                let original = original.ok_or(MailError::Internal)?;
                let date = compose_date(original);
                let source = compose_source(original, &date);
                compose_reply::reply_draft(&source, own, all, body)
            }
            AskCompose::Forward { to, cc, .. } => {
                let original = original.ok_or(MailError::Internal)?;
                let date = compose_date(original);
                let source = compose_source(original, &date);
                if source.text.is_none() {
                    return Err(MailError::InvalidInput);
                }
                compose_reply::forward_draft(&source, plain(to), plain(cc), body)
            }
        };
        check_draft(&draft)?;
        Ok(draft)
    }

    /// The parts of the original a draft may use; no text when it was encrypted.
    fn compose_source<'a>(original: &'a MessageBody, date: &'a str) -> compose_reply::Original<'a> {
        let encrypted = original
            .security
            .as_ref()
            .is_some_and(|security| security.encrypted);
        compose_reply::Original {
            header: &original.header,
            reply_to: &original.reply_to,
            text: (!encrypted)
                .then(|| original.text.as_deref().unwrap_or(&original.header.snippet)),
            date,
        }
    }

    /// The original's date in local time, as the frame's default format.
    fn compose_date(original: &MessageBody) -> String {
        use zephium_calendar::jiff::{tz::TimeZone, Timestamp};
        original
            .header
            .date
            .and_then(|seconds| Timestamp::from_second(seconds).ok())
            .map(|at| {
                at.to_zoned(TimeZone::system())
                    .strftime("%d.%m.%Y %H:%M")
                    .to_string()
            })
            .unwrap_or_default()
    }

    /// The limits of a finished draft, checked again before it is stored or
    /// sent: only what [`ask_compose`] can build passes.
    fn check_draft(draft: &Draft) -> Result<(), MailError> {
        let count = draft.to.len() + draft.cc.len();
        let ok = (1..=MAX_COMPOSE_RECIPIENTS).contains(&count)
            && draft
                .to
                .iter()
                .chain(&draft.cc)
                .all(|address| mail::email_ok(&address.email))
            && subject_ok(&draft.subject)
            && draft.text.chars().count()
                <= MAX_COMPOSE_BODY_CHARS + compose_reply::MAX_ADDED_CHARS
            && draft.bcc.is_empty()
            && draft.html.is_none()
            && upload::files_fit(draft.attachments.iter().map(|file| file.data.len())).is_ok()
            && draft.calendar.is_none()
            && draft.protection.is_none();
        ok.then_some(()).ok_or(MailError::InvalidInput)
    }

    /// Stores a draft made by [`ask_compose`] in the Drafts folder and returns
    /// its Message-ID (servers do not reliably tell the new uid).
    pub(crate) async fn ask_save_draft(
        account: &str,
        draft: &Draft,
    ) -> Result<String, MailErrorV1> {
        let _permit = permit()?;
        let outcome = async {
            check_draft(draft)?;
            let account = load_account(account).await?;
            runtime().engine.save_draft(&account, draft, None).await
        }
        .await;
        log("ask_save_draft", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// Sends a draft made by [`ask_compose`]. The caller asks the person first.
    pub(crate) async fn ask_send_draft(account: &str, draft: &Draft) -> Result<(), MailErrorV1> {
        let _permit = permit()?;
        let outcome = async {
            check_draft(draft)?;
            let account = load_account(account).await?;
            runtime().engine.send(&account, draft).await?;
            Ok::<_, MailError>(())
        }
        .await;
        log("ask_send_draft", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// Sends one iTIP `METHOD:REPLY` message produced by `zephium_calendar`.
    /// The caller supplies the validated `CalendarItipReplyV1` fields; the
    /// model never crafts raw iCalendar text.
    pub(crate) async fn ask_send_invitation_reply(
        account: Option<&str>,
        to: &str,
        subject: &str,
        body_text: &str,
        ics: &str,
    ) -> Result<(), MailErrorV1> {
        let _permit = permit()?;
        let outcome = async {
            let account = match account {
                Some(id) => load_account(id).await?,
                None => {
                    let accounts = db(|cache| cache.accounts()).await?;
                    accounts
                        .into_iter()
                        .find_map(account_from_record)
                        .ok_or(MailError::NotFound)?
                }
            };
            let draft = Draft {
                to: vec![Address {
                    name: None,
                    email: to.to_owned(),
                }],
                cc: Vec::new(),
                bcc: Vec::new(),
                subject: subject.to_owned(),
                text: body_text.to_owned(),
                html: None,
                attachments: Vec::new(),
                in_reply_to: None,
                references: Vec::new(),
                calendar: Some(zephium_mail::model::CalendarBody {
                    method: "REPLY".to_owned(),
                    ics: ics.to_owned(),
                }),
                protection: None,
            };
            runtime().engine.send(&account, &draft).await?;
            Ok::<_, MailError>(())
        }
        .await;
        log("ask_send_invitation_reply", outcome.is_ok());
        outcome.map_err(Into::into)
    }

    /// Opens Mail's compose window with the fields filled in; nothing is sent
    /// until the person presses Send. False when the window could not be told.
    pub(crate) fn ask_open_compose(
        app: &tauri::AppHandle,
        to: &[String],
        cc: &[String],
        subject: &str,
        body: &str,
    ) -> bool {
        if live_admission().is_err() || shutdown_started(app) {
            return false;
        }
        let request = MailComposeRequested {
            mailto: MailtoV1 {
                to: to.to_vec(),
                cc: cc.to_vec(),
                bcc: Vec::new(),
                subject: subject.to_owned(),
                body: body.to_owned(),
            },
        };
        let shown = try_emit_to_privileged(app, MAIN_LABEL, EVENT_COMPOSE, &request);
        if shown {
            let _ = execute_command(app, "mode.mail");
        }
        log("ask_compose", shown);
        shown
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn recent_arguments_are_checked_and_the_page_size_is_clamped() {
            assert_eq!(recent_args("m01", "INBOX", 0), Ok(1));
            assert_eq!(recent_args("m01", "INBOX", 1), Ok(1));
            assert_eq!(recent_args("m01", "INBOX", 25), Ok(25));
            assert_eq!(recent_args("m01", "INBOX", 50), Ok(50));
            assert_eq!(recent_args("m01", "INBOX", 101), Ok(101));
            assert_eq!(recent_args("m01", "INBOX", 500), Ok(101));
            assert_eq!(recent_args("m01", "INBOX", usize::MAX), Ok(101));
            for (account, folder) in [
                ("bad id", "INBOX"),
                ("", "INBOX"),
                ("m01", ""),
                ("m01", "IN\nBOX"),
                ("m01", "IN\0BOX"),
            ] {
                assert_eq!(
                    recent_args(account, folder, 10),
                    Err(MailError::InvalidInput),
                    "{account:?} {folder:?}"
                );
            }
            let long = "f".repeat(zephium_mail::limits::MAX_FOLDER_NAME_BYTES + 1);
            assert_eq!(recent_args("m01", &long, 10), Err(MailError::InvalidInput));
        }

        #[test]
        fn folder_roles_are_named_and_other_has_no_name() {
            for (text, role) in [
                ("inbox", Some("inbox")),
                ("sent", Some("sent")),
                ("drafts", Some("drafts")),
                ("trash", Some("trash")),
                ("archive", Some("archive")),
                ("junk", Some("junk")),
                ("other", None),
                ("", None),
                ("something else", None),
            ] {
                assert_eq!(ask_role(text), role, "{text:?}");
            }
        }

        #[test]
        fn a_folder_still_being_counted_says_its_counts_are_not_known_yet() {
            let record = MailFolderRecord {
                path: "Label/a".into(),
                name: "a".into(),
                delimiter: Some("/".into()),
                role: "other".into(),
                unread: 2,
                total: 6,
                uid_validity: Some(1),
                uid_next: Some(7),
                highest_modseq: None,
                selectable: true,
            };
            let pending: std::collections::HashSet<String> = ["Label/a".to_owned()].into();
            let counting = ask_folder_of(&record, &pending);
            assert_eq!(counting.path, "Label/a");
            assert_eq!((counting.total, counting.unread), (Some(6), Some(2)));
            assert!(!counting.counts_known);
            let counted = ask_folder_of(&record, &std::collections::HashSet::new());
            assert_eq!((counted.total, counted.unread), (Some(6), Some(2)));
            assert!(counted.counts_known);
        }

        #[test]
        fn a_fresh_listing_replaces_old_counts_and_an_uncounted_label_keeps_them() {
            let saved = |path: &str| AskFolder {
                path: path.into(),
                role: None,
                total: Some(0),
                unread: Some(0),
                counts_known: true,
            };
            let live = |path: &str, counts_known: bool| mail::Folder {
                path: path.into(),
                name: path.into(),
                delimiter: None,
                role: FolderRole::Other,
                unread: 1,
                total: 16,
                uid_validity: None,
                uid_next: None,
                highest_modseq: None,
                special_use: false,
                selectable: true,
                counts_known,
            };
            let mut folders = [saved("Moved here"), saved("Label"), saved("Gone")];
            take_live_counts(
                &mut folders,
                &[live("Moved here", true), live("Label", false)],
            );
            assert_eq!((folders[0].total, folders[0].unread), (Some(16), Some(1)));
            assert_eq!(folders[1], saved("Label"));
            assert_eq!(folders[2], saved("Gone"));
        }

        #[tokio::test]
        async fn a_private_window_or_disabled_mail_refuses_before_any_read() {
            assert_eq!(
                ask_folders_with(true, true, "m01").await,
                Err(MailErrorV1::Private)
            );
            assert_eq!(
                ask_folders_with(false, false, "m01").await,
                Err(MailErrorV1::Disabled)
            );
            assert_eq!(
                ask_recent_with(true, true, ("m01", "INBOX"), None, 10, false).await,
                Err(MailErrorV1::Private)
            );
            assert_eq!(
                ask_recent_with(true, false, ("m01", "INBOX"), None, 10, true).await,
                Err(MailErrorV1::Private)
            );
            assert_eq!(
                ask_recent_with(false, false, ("m01", "INBOX"), None, 10, false).await,
                Err(MailErrorV1::Disabled)
            );
            assert_eq!(admission(true, true), Err(MailErrorV1::Private));
        }

        #[tokio::test]
        async fn the_cache_answers_on_every_failed_or_slow_server_read() {
            let bound = Duration::from_secs(5);
            assert!(refreshed(async { Ok(true) }, bound).await);
            assert!(!refreshed(async { Ok(false) }, bound).await);
            for error in [
                MailError::Offline,
                MailError::Timeout,
                MailError::Tls,
                MailError::Busy,
                MailError::AuthFailed,
                MailError::NotFound,
            ] {
                assert!(
                    !refreshed(async move { Err(error) }, bound).await,
                    "{error:?}"
                );
            }
            let slow = std::future::pending::<Result<bool, MailError>>();
            assert!(!refreshed(slow, Duration::from_millis(10)).await);
        }

        fn reference(account: &str, folder: &str, uid: u32) -> MailRefV1 {
            MailRefV1 {
                account: account.to_owned(),
                folder: folder.to_owned(),
                uid,
            }
        }

        #[test]
        fn copy_arguments_are_checked_without_touching_the_cache() {
            let one = reference("m01", "INBOX", 7);
            assert_eq!(
                copy_args(std::slice::from_ref(&one), "Work"),
                Ok(("m01".to_owned(), "INBOX".to_owned(), vec![7]))
            );
            let too_many: Vec<_> = (1..=51).map(|uid| reference("m01", "INBOX", uid)).collect();
            assert!(copy_args(&too_many[..50], "Work").is_ok());
            for (refs, target) in [
                (Vec::new(), "Work"),
                (too_many.clone(), "Work"),
                (vec![one.clone(), reference("m02", "INBOX", 8)], "Work"),
                (vec![one.clone(), reference("m01", "Sent", 8)], "Work"),
                (vec![reference("m01", "INBOX", 0)], "Work"),
                (vec![one.clone()], "INBOX"),
                (vec![one.clone()], "Wo\nrk"),
                (vec![one.clone()], ""),
            ] {
                assert_eq!(
                    copy_args(&refs, target),
                    Err(MailError::InvalidInput),
                    "{refs:?} {target:?}"
                );
            }
        }

        #[tokio::test]
        async fn bad_arguments_are_refused_without_touching_the_cache() {
            for account in ["bad id", "", "m 01", "m01/../x"] {
                assert_eq!(
                    ask_folders_with(false, true, account).await,
                    Err(MailErrorV1::InvalidInput),
                    "{account:?}"
                );
            }
            for (account, folder, limit) in [
                ("bad id", "INBOX", 10),
                ("m01", "", 10),
                ("m01", "IN\nBOX", 10),
                ("m01", "IN\nBOX", 0),
                ("m01", "IN\nBOX", 500),
            ] {
                assert_eq!(
                    ask_recent_with(false, true, (account, folder), Some(5), limit, false).await,
                    Err(MailErrorV1::InvalidInput),
                    "{account:?} {folder:?} {limit}"
                );
            }
        }

        fn new_mail(to: Vec<String>, subject: &str) -> AskCompose {
            AskCompose::New {
                to,
                cc: Vec::new(),
                subject: subject.to_owned(),
            }
        }

        fn forward_to(email: &str) -> AskCompose {
            AskCompose::Forward {
                reference: reference("m01", "INBOX", 7),
                to: vec![email.to_owned()],
                cc: Vec::new(),
            }
        }

        fn received(encrypted: bool) -> MessageBody {
            MessageBody {
                header: MessageHeader {
                    subject: "Plan".to_owned(),
                    message_id: Some("m4@x".to_owned()),
                    from: vec![Address {
                        name: None,
                        email: "ann@x.org".to_owned(),
                    }],
                    snippet: "secret words".to_owned(),
                    ..MessageHeader::default()
                },
                text: Some("secret words".to_owned()),
                security: Some(zephium_mail::crypto::Security {
                    protocol: zephium_mail::crypto::Protocol::OpenPgp,
                    encrypted,
                    signature: None,
                    problem: None,
                }),
                ..MessageBody::default()
            }
        }

        #[tokio::test]
        async fn compose_refuses_bad_arguments_before_any_read() {
            let ann = || vec!["ann@x.org".to_owned()];
            let many: Vec<String> = (0..21).map(|n| format!("p{n}@x.org")).collect();
            let reply = |account: &str, uid| AskCompose::Reply {
                reference: reference(account, "INBOX", uid),
                all: false,
            };
            for (account, kind, body) in [
                ("m01", new_mail(many, "S"), String::new()),
                ("m01", new_mail(Vec::new(), "S"), String::new()),
                ("m01", new_mail(vec!["nonsense".into()], "S"), String::new()),
                ("m01", new_mail(ann(), &"s".repeat(201)), String::new()),
                ("m01", new_mail(ann(), "S\r\nBcc: b@x.org"), String::new()),
                ("m01", new_mail(ann(), "S"), "b".repeat(20_001)),
                ("bad id", new_mail(ann(), "S"), String::new()),
                ("m01", forward_to("c@@x.org"), String::new()),
                ("m01", reply("m02", 7), String::new()),
                ("m01", reply("m01", 0), String::new()),
            ] {
                assert_eq!(
                    ask_compose_with(false, true, account, kind.clone(), &body).await,
                    Err(MailErrorV1::InvalidInput),
                    "{kind:?}"
                );
            }
            assert_eq!(
                ask_compose_with(true, true, "m01", new_mail(ann(), "S"), "").await,
                Err(MailErrorV1::Private)
            );
            assert_eq!(
                ask_compose_with(false, false, "m01", new_mail(ann(), "S"), "").await,
                Err(MailErrorV1::Disabled)
            );
        }

        #[test]
        fn the_text_of_an_encrypted_original_never_enters_a_draft() {
            let own = ["me@example.com".to_owned()];
            let reply = || AskCompose::Reply {
                reference: reference("m01", "INBOX", 7),
                all: true,
            };
            let secret = received(true);
            assert_eq!(
                build_draft(forward_to("bob@x.org"), Some(&secret), &own, "See"),
                Err(MailError::InvalidInput)
            );
            let draft = build_draft(reply(), Some(&secret), &own, "Yes").unwrap();
            assert_eq!(draft.text, "Yes");
            let signed = received(false);
            for kind in [reply(), forward_to("bob@x.org")] {
                let draft = build_draft(kind, Some(&signed), &own, "Yes").unwrap();
                assert!(draft.text.contains("secret words"));
            }
        }

        #[test]
        fn a_finished_draft_is_checked_again() {
            let good = build_draft(
                new_mail(vec!["ann@x.org".to_owned()], "S"),
                None,
                &[],
                "Hello",
            )
            .unwrap();
            assert_eq!(check_draft(&good), Ok(()));
            let blind = Draft {
                bcc: good.to.clone(),
                ..good.clone()
            };
            let rich = Draft {
                html: Some("<p>Hello</p>".to_owned()),
                ..good.clone()
            };
            let crowded = Draft {
                cc: vec![good.to[0].clone(); 20],
                ..good
            };
            for draft in [blind, rich, crowded] {
                assert_eq!(check_draft(&draft), Err(MailError::InvalidInput));
            }
        }
    }
}
// ask_tools ends here

/// Fetches the remote images ("Load images") of one message as `data:` URLs.
/// Only `https:` images that the message's own HTML references are fetched,
/// with bounded count, size, time and redirects, from public addresses only,
/// without cookies or credentials; anything that cannot be fetched safely is
/// left out. The frame's CSP stays closed: it only ever shows `data:` images.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_fetch_remote_images(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uid: u32,
    urls: Vec<String>,
) -> Reply<Vec<MailRemoteImageV1>> {
    let _permit = gate(&caller, "mail_fetch_remote_images")?;
    let outcome = async {
        let account = load_account(&account).await?;
        let body = read_body(&account, &folder, uid).await?;
        // An encrypted message never loads remote images: an address in its
        // decrypted text could carry that text out (EFAIL).
        if body
            .security
            .as_ref()
            .is_some_and(|security| security.encrypted)
        {
            return Err(MailError::InvalidInput);
        }
        let html = body.html.as_deref().ok_or(MailError::InvalidInput)?;
        let fetcher = ReqwestImages::new();
        remote_images::fetch_remote_images(html, &urls, &fetcher).await
    }
    .await;
    log("fetch_remote_images", outcome.is_ok());
    outcome
        .map(|images| {
            images
                .into_iter()
                .map(|image| MailRemoteImageV1 {
                    url: image.url,
                    data_url: image.data_url,
                })
                .collect()
        })
        .map_err(Into::into)
}

/// The bytes of one calendar part, base64, for `calendar_invitation_parse`.
/// Only a part the message listed as a calendar invitation is handed out,
/// at most 1 MiB; nothing is written to disk and nothing is sent.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_invitation_bytes(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uid: u32,
    part: u32,
) -> Reply<String> {
    use base64::Engine as _;
    let _permit = gate(&caller, "mail_invitation_bytes")?;
    let outcome = invitation_part(&account, &folder, uid, part)
        .await
        .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes));
    log("invitation_bytes", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The bytes of one calendar part, read from the stored message. Refuses a
/// part that is not a calendar part or is over 1 MiB.
pub(crate) async fn invitation_part(
    account: &str,
    folder: &str,
    uid: u32,
    part: u32,
) -> Result<Vec<u8>, MailError> {
    let account = load_account(account).await?;
    let (info, bytes) = runtime()
        .engine
        .attachment(&account, folder, uid, part)
        .await?;
    if !info.is_calendar() || bytes.len() > zephium_mail::limits::MAX_INVITATION_BYTES {
        return Err(MailError::InvalidInput);
    }
    Ok(bytes)
}

/// How a mail refusal reads to the calendar card (T-1156): the card treats
/// every refusal as "could not be read", so only the broad kind is kept.
fn calendar_refusal(error: MailErrorV1) -> zephium_calendar::CalendarError {
    use zephium_calendar::CalendarError as Calendar;
    match error {
        MailErrorV1::InvalidInput => Calendar::InvalidInput,
        MailErrorV1::NotFound => Calendar::NotFound,
        MailErrorV1::TooLarge => Calendar::TooLarge,
        MailErrorV1::Offline
        | MailErrorV1::Tls
        | MailErrorV1::Protocol
        | MailErrorV1::ServerRejected => Calendar::Network,
        MailErrorV1::Timeout => Calendar::Timeout,
        MailErrorV1::AuthFailed | MailErrorV1::Credentials => Calendar::Unauthorized,
        MailErrorV1::Busy => Calendar::Limit,
        MailErrorV1::Disabled | MailErrorV1::Private | MailErrorV1::Unsupported => {
            Calendar::Unsupported
        }
        _ => Calendar::Server,
    }
}

/// Fork (T-1156): reads one calendar part of a stored message and parses it
/// as `calendar_invitation_parse` does, all in the backend. The host drops a
/// command body over 64 KiB, so a large invitation (over about 45 KB) cannot
/// travel back from the frame as base64; the frame names the message and the
/// part (`message`) instead and gets the same answer. The stored message is the source
/// of the bytes and of the signature check, so no caller-supplied bytes are
/// trusted. Nothing is written and nothing is sent.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_invitation_parse(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    message: dkim::CalendarInvitationMessageV1,
    own_addresses: Vec<String>,
    from_addresses: Vec<String>,
) -> Result<zephium_calendar::service::CalendarInvitationV1, zephium_calendar::CalendarError> {
    use base64::Engine as _;
    let bytes = {
        let _permit = gate(&caller, "mail_invitation_parse").map_err(calendar_refusal)?;
        let outcome =
            invitation_part(&message.account, &message.folder, message.uid, message.part).await;
        log("invitation_parse", outcome.is_ok());
        outcome.map_err(|error| calendar_refusal(error.into()))?
    };
    crate::calendar::calendar_invitation_parse(
        caller,
        app,
        base64::engine::general_purpose::STANDARD.encode(bytes),
        own_addresses,
        from_addresses,
        Some(message),
    )
    .await
}

/// Fork (T-704): files the person dropped on the window. The window's native
/// drop handler records them; Mail's compose reads only these paths, only for
/// a short while, so the frame can never name any other file to attach.
static DROPPED: Mutex<Option<(std::time::Instant, Vec<std::path::PathBuf>)>> = Mutex::new(None);
/// How long a drop may be read after it landed.
const DROP_TTL: Duration = Duration::from_secs(60);
/// Paths one drop keeps.
const MAX_DROPPED_PATHS: usize = 20;
/// The largest dropped file read, the same cap as a picked one.
const MAX_DROPPED_BYTES: u64 = 15 * 1024 * 1024;

/// Called from the window's drop handler for every drop.
pub(crate) fn note_dropped(paths: &[std::path::PathBuf]) {
    if let Ok(mut kept) = DROPPED.lock() {
        *kept = Some((
            std::time::Instant::now(),
            paths.iter().take(MAX_DROPPED_PATHS).cloned().collect(),
        ));
    }
}

/// True when `path` is one of the latest drop's paths and the drop is fresh.
pub(crate) fn dropped_recently(path: &std::path::Path, now: std::time::Instant) -> bool {
    DROPPED.lock().ok().is_some_and(|kept| {
        kept.as_ref().is_some_and(|(at, paths)| {
            now.saturating_duration_since(*at) <= DROP_TTL
                && paths.iter().any(|known| known == path)
        })
    })
}

/// A content type for an attachment by its file name; unknown is a plain
/// byte stream.
fn content_type_for(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "txt" | "log" | "md" => "text/plain",
        "csv" => "text/csv",
        "ics" => "text/calendar",
        "eml" => "message/rfc822",
        "zip" => "application/zip",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// Reads one file the person just dropped on the window, for a message being
/// written. Any path not in the latest drop is `forbidden`; a folder or a
/// file over 15 MiB is refused.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_attach_dropped(
    caller: WebviewWindow,
    path: String,
) -> Reply<MailOutgoingAttachmentV1> {
    use base64::Engine as _;
    let _permit = gate(&caller, "mail_attach_dropped")?;
    let path = std::path::PathBuf::from(path);
    if !dropped_recently(&path, std::time::Instant::now()) {
        log("attach_dropped", false);
        return Err(MailErrorV1::InvalidInput);
    }
    let read = tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&path).map_err(|_| MailError::NotFound)?;
        if !meta.is_file() {
            return Err(MailError::InvalidInput);
        }
        if meta.len() > MAX_DROPPED_BYTES {
            return Err(MailError::TooLarge);
        }
        let mut bytes = Vec::new();
        use std::io::Read as _;
        std::fs::File::open(&path)
            .map_err(|_| MailError::NotFound)?
            .take(MAX_DROPPED_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| MailError::Internal)?;
        if bytes.len() as u64 > MAX_DROPPED_BYTES {
            return Err(MailError::TooLarge);
        }
        let filename = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "attachment".to_owned());
        Ok((filename, bytes))
    })
    .await
    .map_err(|_| MailError::Internal)
    .and_then(|outcome| outcome);
    log("attach_dropped", read.is_ok());
    let (filename, bytes) = read.map_err(MailErrorV1::from)?;
    Ok(MailOutgoingAttachmentV1 {
        content_type: content_type_for(&filename).to_owned(),
        filename,
        data_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

/// Forgets the mail cache encryption key and deletes every cached message
/// across all accounts. Accounts, folders and passwords stay.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_clear_cache(caller: WebviewWindow) -> Reply<()> {
    let _permit = gate(&caller, "mail_clear_cache")?;
    let outcome = async {
        *CACHE_KEY.lock().unwrap_or_else(|e| e.into_inner()) = None;
        runtime().engine.forget_rows();
        tokio::task::spawn_blocking(|| OsKeyVault.remove())
            .await
            .map_err(|_| MailError::Internal)??;
        db(|cache| cache.clear_messages()).await?;
        Ok::<_, MailError>(())
    }
    .await;
    log("clear_cache", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Saves one attachment where the person chooses. The bytes never reach the frame.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_attachment(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uid: u32,
    part: u32,
) -> Reply<MailSaveOutcomeV1> {
    use tauri_plugin_dialog::DialogExt;
    let _permit = gate(&caller, "mail_attachment")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        let account = load_account(&account).await?;
        let (info, bytes) = runtime()
            .engine
            .attachment(&account, &folder, uid, part)
            .await?;
        let name = info.filename.clone();
        let picked = tokio::task::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_file_name(&name)
                .blocking_save_file()
        })
        .await
        .map_err(|_| MailError::Internal)?;
        let Some(path) = picked.and_then(|picked| picked.into_path().ok()) else {
            return Ok(MailSaveOutcomeV1::Cancelled);
        };
        tokio::task::spawn_blocking(move || write_attachment(&path, &bytes))
            .await
            .map_err(|_| MailError::Internal)?
            .map_err(|_| MailError::Internal)?;
        Ok::<_, MailError>(MailSaveOutcomeV1::Saved)
    }
    .await;
    log("attachment", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// At most this many attachments are saved by one Save all.
const MAX_SAVE_ALL: usize = 50;
/// Previews are drawn only for attachments up to this size.
const MAX_PREVIEW_BYTES: usize = 10 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailSaveAllV1 {
    /// `cancelled` when the person closed the folder picker.
    pub(crate) outcome: MailSaveOutcomeV1,
    /// Files written.
    pub(crate) saved: u32,
    /// Attachments that could not be read or written.
    pub(crate) failed: u32,
}

/// Saves several attachments of one message into a folder the person picks.
/// Names are cleaned again and never overwrite a file that is already there.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_save_attachments(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uid: u32,
    parts: Vec<u32>,
) -> Reply<MailSaveAllV1> {
    use tauri_plugin_dialog::DialogExt;
    let _permit = gate(&caller, "mail_save_attachments")?;
    if parts.is_empty() || parts.len() > MAX_SAVE_ALL {
        return Err(MailErrorV1::InvalidInput);
    }
    let mut parts = parts;
    parts.sort_unstable();
    parts.dedup();
    let app = caller.app_handle().clone();
    let outcome = async {
        folder_path_input(&folder)?;
        let account = load_account(&account).await?;
        let picked =
            tokio::task::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
                .await
                .map_err(|_| MailError::Internal)?;
        let Some(dir) = picked.and_then(|picked| picked.into_path().ok()) else {
            return Ok(MailSaveAllV1 {
                outcome: MailSaveOutcomeV1::Cancelled,
                saved: 0,
                failed: 0,
            });
        };
        let (mut saved, mut failed) = (0u32, 0u32);
        let mut taken = std::collections::HashSet::new();
        for part in parts {
            let Ok((info, bytes)) = runtime()
                .engine
                .attachment(&account, &folder, uid, part)
                .await
            else {
                failed += 1;
                continue;
            };
            let dir = dir.clone();
            let name = zephium_mail::mime::sanitize_filename(&info.filename);
            let wanted = taken_free_name(&name, &mut taken);
            let written = tokio::task::spawn_blocking(move || {
                let path = free_path(&dir, &wanted)?;
                write_new_attachment(&path, &bytes)
            })
            .await
            .map_err(|_| MailError::Internal)?;
            if written.is_ok() {
                saved += 1;
            } else {
                failed += 1;
            }
        }
        Ok::<_, MailError>(MailSaveAllV1 {
            outcome: MailSaveOutcomeV1::Saved,
            saved,
            failed,
        })
    }
    .await;
    log("save_attachments", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// `name`, or `name (2)`, `name (3)`... when an earlier attachment of the same
/// Save all already took it (case-insensitive, as on Windows).
fn taken_free_name(name: &str, taken: &mut std::collections::HashSet<String>) -> String {
    for n in 1..=MAX_SAVE_ALL + 1 {
        let candidate = numbered(name, n);
        if taken.insert(candidate.to_lowercase()) {
            return candidate;
        }
    }
    name.to_owned()
}

fn numbered(name: &str, n: usize) -> String {
    if n <= 1 {
        return name.to_owned();
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
        _ => format!("{name} ({n})"),
    }
}

/// The first `name`, `name (2)`... that does not exist yet in `dir`.
fn free_path(dir: &std::path::Path, name: &str) -> std::io::Result<std::path::PathBuf> {
    for n in 1..=100 {
        let path = dir.join(numbered(name, n));
        if !path.exists() {
            return Ok(path);
        }
    }
    Err(std::io::Error::other("no free name"))
}

/// Writes a new file and never replaces one that appeared meanwhile.
fn write_new_attachment(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("missing directory"))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path).map_err(|error| error.error)?;
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailAttachmentPreviewV1 {
    /// `image/png`, `image/jpeg`, `image/gif`, `image/webp` or `application/pdf`,
    /// decided from the bytes, never from the declared type.
    pub(crate) content_type: String,
    pub(crate) data_base64: String,
}

/// The kind of file the bytes are, for the few kinds Mail previews. SVG and
/// every other type are refused: they can carry script or need a parser here.
fn preview_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else {
        None
    }
}

/// The bytes of one image or PDF attachment for an inline preview, at most
/// 10 MiB. Any other kind answers `invalid_input`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_attachment_preview(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uid: u32,
    part: u32,
) -> Reply<MailAttachmentPreviewV1> {
    use base64::Engine as _;
    let _permit = gate(&caller, "mail_attachment_preview")?;
    let outcome = async {
        folder_path_input(&folder)?;
        let account = load_account(&account).await?;
        let (_, bytes) = runtime()
            .engine
            .attachment(&account, &folder, uid, part)
            .await?;
        if bytes.len() > MAX_PREVIEW_BYTES {
            return Err(MailError::TooLarge);
        }
        let kind = preview_kind(&bytes).ok_or(MailError::InvalidInput)?;
        Ok::<_, MailError>(MailAttachmentPreviewV1 {
            content_type: kind.to_owned(),
            data_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        })
    }
    .await;
    log("attachment_preview", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Largest file a draft taken up again carries back into the message: the
/// same per-file cap the compose pane has for a file the person attaches.
const MAX_DRAFT_ATTACHMENT_BYTES: usize = 15 * 1024 * 1024;

/// Fork (T-743): one attachment of a stored draft, read back so the draft can
/// be written on and sent again with it. Bounded like a newly attached file.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_draft_attachment(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uid: u32,
    part: u32,
) -> Reply<MailOutgoingAttachmentV1> {
    use base64::Engine as _;
    let _permit = gate(&caller, "mail_draft_attachment")?;
    let outcome = async {
        folder_path_input(&folder)?;
        let account = load_account(&account).await?;
        let (info, bytes) = runtime()
            .engine
            .attachment(&account, &folder, uid, part)
            .await?;
        draft_attachment(&info.filename, &info.content_type, &bytes).map(
            |(filename, content_type)| MailOutgoingAttachmentV1 {
                filename,
                content_type,
                data_base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
            },
        )
    }
    .await;
    log("draft_attachment", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The name and type a draft's attachment goes back into the message with,
/// or why it cannot: too large for a compose attachment.
fn draft_attachment(
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) -> Result<(String, String), MailError> {
    if bytes.len() > MAX_DRAFT_ATTACHMENT_BYTES {
        return Err(MailError::TooLarge);
    }
    let filename = if filename.trim().is_empty() {
        "attachment".to_owned()
    } else {
        filename.to_owned()
    };
    let content_type = if content_type.trim().is_empty() {
        "application/octet-stream".to_owned()
    } else {
        content_type.to_owned()
    };
    Ok((filename, content_type))
}

fn write_attachment(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("missing directory"))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn announce_removed(app: &tauri::AppHandle, account: &str, folder: &str) {
    emit(
        app,
        &MailChanged {
            account: account.to_owned(),
            kind: MailChangeKindV1::Removed,
            folder: Some(folder.to_owned()),
            unread: 0,
            new_messages: 0,
        },
    );
}

/// Sets or clears `\Seen`, `\Flagged` or `\Deleted` on messages.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_set_flags(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uids: Vec<u32>,
    flag: MailFlagV1,
    on: bool,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_set_flags")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        let account = load_account(&account).await?;
        let (kind, bit) = flag_kind(flag);
        runtime()
            .engine
            .set_flag(&account, &folder, &uids, kind, on)
            .await?;
        let (id, path, uids) = (account.id.clone(), folder.clone(), uids);
        let _ = db(move |cache| cache.update_flag_bit(&id, &path, &uids, bit, on)).await;
        emit(
            &app,
            &MailChanged {
                account: account.id,
                kind: MailChangeKindV1::Counts,
                folder: Some(folder),
                unread: 0,
                new_messages: 0,
            },
        );
        Ok::<_, MailError>(())
    }
    .await;
    log("set_flags", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Moves messages to another folder.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_move(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uids: Vec<u32>,
    destination: String,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_move")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        let account = load_account(&account).await?;
        runtime()
            .engine
            .move_messages(&account, &folder, &uids, &destination)
            .await?;
        let (id, path, gone) = (account.id.clone(), folder.clone(), uids);
        let _ = db(move |cache| cache.remove_messages(&id, &path, &gone)).await;
        announce_removed(&app, &account.id, &folder);
        recount(&app, &account, vec![folder, destination], false);
        Ok::<_, MailError>(())
    }
    .await;
    log("move", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// What deleting a folder takes with it, for the confirmation (T-353).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailDeleteImpactV1 {
    /// Messages in the folder and in every folder below it.
    pub(crate) messages: u32,
    /// Folders below it, at any depth.
    pub(crate) subfolders: u32,
}

/// A folder level typed in the frame, checked before any account is loaded:
/// 1 to 255 characters once trimmed, no control characters. The engine
/// checks it again against the account's delimiter and protected folders.
fn folder_name_input(name: &str) -> Result<(), MailError> {
    let leaf = name.trim();
    let count = leaf.chars().count();
    if count == 0
        || count > zephium_mail::engine::MAX_FOLDER_LEAF_CHARS
        || leaf.chars().any(char::is_control)
    {
        return Err(MailError::InvalidInput);
    }
    Ok(())
}

/// A folder path sent back by the frame (one it was given by `mail_folders`).
fn folder_path_input(path: &str) -> Result<(), MailError> {
    if path.is_empty()
        || path.len() > zephium_mail::limits::MAX_FOLDER_NAME_BYTES
        || path.chars().any(char::is_control)
    {
        return Err(MailError::InvalidInput);
    }
    Ok(())
}

/// After a folder command: stores the account's new folder list and tells the
/// frame to read it again. A failed refresh never fails the command that
/// already succeeded on the server.
async fn folders_changed(app: &tauri::AppHandle, account: &Account) {
    let runtime = runtime();
    let _ = refresh_folders(app, &runtime, account).await;
    emit(
        app,
        &MailChanged {
            account: account.id.clone(),
            kind: MailChangeKindV1::Counts,
            folder: None,
            unread: 0,
            new_messages: 0,
        },
    );
}

/// Creates a folder at the top level or under `parent`; returns its path.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_create_folder(
    caller: WebviewWindow,
    account: String,
    parent: Option<String>,
    name: String,
) -> Reply<String> {
    // The gate's permit is released at once: the function takes its own.
    drop(gate(&caller, "mail_create_folder")?);
    let app = caller.app_handle().clone();
    ask_folders::ask_create_folder(&app, &account, parent.as_deref(), &name).await
}

/// Renames a folder and puts it under `new_parent` (`None` is the top level);
/// returns its new path. INBOX and special-use folders are refused.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_rename_folder(
    caller: WebviewWindow,
    account: String,
    path: String,
    new_parent: Option<String>,
    new_name: String,
) -> Reply<String> {
    // The gate's permit is released at once: the function takes its own.
    drop(gate(&caller, "mail_rename_folder")?);
    let app = caller.app_handle().clone();
    ask_folders::ask_rename_folder(&app, &account, &path, new_parent.as_deref(), &new_name).await
}

/// Deletes a user folder with its messages; one with subfolders only when
/// `with_subfolders` (the person confirmed what `mail_folder_delete_impact` said).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_delete_folder(
    caller: WebviewWindow,
    account: String,
    path: String,
    with_subfolders: bool,
) -> Reply<()> {
    // The gate's permit is released at once: the function takes its own.
    drop(gate(&caller, "mail_delete_folder")?);
    let app = caller.app_handle().clone();
    ask_folders::ask_delete_folder(&app, &account, &path, with_subfolders).await
}

/// How many messages and subfolders deleting a folder would remove.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_folder_delete_impact(
    caller: WebviewWindow,
    account: String,
    path: String,
) -> Reply<MailDeleteImpactV1> {
    // The gate's permit is released at once: the function takes its own.
    drop(gate(&caller, "mail_folder_delete_impact")?);
    ask_folders::ask_folder_impact(&account, &path).await
}

/// A message as sent, for "View source" (T-354): text with invalid UTF-8
/// replaced, cut at the engine's bound; `truncated` says it was cut.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailSourceV1 {
    pub(crate) text: String,
    pub(crate) truncated: bool,
}

/// Marks every message of a folder read; returns how many changed.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_mark_folder_read(
    caller: WebviewWindow,
    account: String,
    folder: String,
) -> Reply<u32> {
    // The gate's permit is released at once: the function takes its own.
    drop(gate(&caller, "mail_mark_folder_read")?);
    let app = caller.app_handle().clone();
    ask_folders::ask_mark_folder_read(&app, &account, &folder).await
}

/// Removes every message of the Trash or Junk folder for good; returns how
/// many went. `expected_count` is the count the person confirmed: a folder
/// that is not server-marked Trash or Junk, or whose count changed, answers
/// `invalid_input` and nothing is removed (the engine enforces both).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_empty_folder(
    caller: WebviewWindow,
    account: String,
    folder: String,
    expected_count: u32,
) -> Reply<u32> {
    let _permit = gate(&caller, "mail_empty_folder")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        folder_path_input(&folder)?;
        let account = load_account(&account).await?;
        let removed = runtime()
            .engine
            .empty_folder(&account, &folder, expected_count)
            .await?;
        let runtime = runtime();
        let _ = refresh_folders(&app, &runtime, &account).await;
        announce_removed(&app, &account.id, &folder);
        Ok::<_, MailError>(removed)
    }
    .await;
    log("empty_folder", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Copies messages to another folder; the originals stay.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_copy(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uids: Vec<u32>,
    destination: String,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_copy")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        folder_path_input(&folder)?;
        folder_path_input(&destination)?;
        let account = load_account(&account).await?;
        runtime()
            .engine
            .copy_messages(&account, &folder, &uids, &destination)
            .await?;
        let runtime = runtime();
        let _ = refresh_folders(&app, &runtime, &account).await;
        emit(
            &app,
            &MailChanged {
                account: account.id.clone(),
                kind: MailChangeKindV1::Counts,
                folder: Some(destination),
                unread: 0,
                new_messages: 0,
            },
        );
        Ok::<_, MailError>(())
    }
    .await;
    log("copy", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The file name an exported message is offered under: the cleaned subject
/// (or "message") with an `.eml` extension.
fn eml_name(subject: &str) -> String {
    let base: String = subject.chars().take(80).collect();
    let mut name = zephium_mail::mime::sanitize_filename(base.trim());
    if name == "attachment" {
        "message".clone_into(&mut name);
    }
    if !name.to_ascii_lowercase().ends_with(".eml") {
        name.push_str(".eml");
    }
    name
}

/// Saves one message as an `.eml` file where the person chooses. The bytes
/// never reach the frame.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_export_eml(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uid: u32,
    subject: String,
) -> Reply<MailSaveOutcomeV1> {
    use tauri_plugin_dialog::DialogExt;
    let _permit = gate(&caller, "mail_export_eml")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        folder_path_input(&folder)?;
        let account = load_account(&account).await?;
        let bytes = runtime().engine.raw_message(&account, &folder, uid).await?;
        let name = eml_name(&subject);
        let picked = tokio::task::spawn_blocking(move || {
            app.dialog()
                .file()
                .add_filter("Email message", &["eml"])
                .set_file_name(&name)
                .blocking_save_file()
        })
        .await
        .map_err(|_| MailError::Internal)?;
        let Some(path) = picked.and_then(|picked| picked.into_path().ok()) else {
            return Ok(MailSaveOutcomeV1::Cancelled);
        };
        tokio::task::spawn_blocking(move || write_attachment(&path, &bytes))
            .await
            .map_err(|_| MailError::Internal)?
            .map_err(|_| MailError::Internal)?;
        Ok::<_, MailError>(MailSaveOutcomeV1::Saved)
    }
    .await;
    log("export_eml", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// One message as sent, for "View source". Bounded by the engine.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_source(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uid: u32,
) -> Reply<MailSourceV1> {
    let _permit = gate(&caller, "mail_source")?;
    let outcome = async {
        folder_path_input(&folder)?;
        let account = load_account(&account).await?;
        let (text, truncated) = runtime().engine.raw_source(&account, &folder, uid).await?;
        Ok::<_, MailError>(MailSourceV1 { text, truncated })
    }
    .await;
    log("source", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Deletes messages: into Trash, or for good from Trash. An account with no
/// Trash folder answers `no_trash` and removes nothing, unless `permanent` is
/// true, which the frame sets only after the person confirmed.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_delete(
    caller: WebviewWindow,
    account: String,
    folder: String,
    uids: Vec<u32>,
    permanent: bool,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_delete")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        let account = load_account(&account).await?;
        runtime()
            .engine
            .delete(&account, &folder, &uids, permanent)
            .await?;
        let (id, path, gone) = (account.id.clone(), folder.clone(), uids);
        let _ = db(move |cache| cache.remove_messages(&id, &path, &gone)).await;
        announce_removed(&app, &account.id, &folder);
        recount(&app, &account, vec![folder], true);
        Ok::<_, MailError>(())
    }
    .await;
    log("delete", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Sends a message, then files a copy in Sent when the account asks for it.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_send(
    caller: WebviewWindow,
    account: String,
    draft: MailDraftV1,
) -> Reply<MailSendOutcomeV1> {
    let _permit = gate(&caller, "mail_send")?;
    let outcome = send_draft(&account, &draft).await;
    log("send", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// What `mail_send` does, for a draft the frame delivered whole or in pieces
/// (`mail_send_staged`, T-1154).
async fn send_draft(account: &str, draft: &MailDraftV1) -> Result<MailSendOutcomeV1, MailError> {
    let account = load_account(account).await?;
    let draft = draft_in(draft).map_err(|_| MailError::InvalidInput)?;
    let sent = runtime().engine.send(&account, &draft).await?;
    Ok(MailSendOutcomeV1 {
        sent: true,
        saved_copy: sent.saved_copy,
    })
}

/// Stores a draft in the Drafts folder and returns its Message-ID; with
/// `replaces` (an id it returned before) the earlier copy is removed (T-705).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_save_draft(
    caller: WebviewWindow,
    account: String,
    draft: MailDraftV1,
    replaces: Option<String>,
) -> Reply<String> {
    let _permit = gate(&caller, "mail_save_draft")?;
    let outcome = save_draft_as(&account, &draft, replaces.as_deref()).await;
    log("save_draft", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// What `mail_save_draft` does (`mail_save_draft_staged`, T-1154).
async fn save_draft_as(
    account: &str,
    draft: &MailDraftV1,
    replaces: Option<&str>,
) -> Result<String, MailError> {
    let account = load_account(account).await?;
    let draft = draft_in(draft).map_err(|_| MailError::InvalidInput)?;
    runtime()
        .engine
        .save_draft(&account, &draft, replaces)
        .await
}

/// Removes a stored draft by the Message-ID `mail_save_draft` returned, after
/// it was sent or when the person discards it (T-705). Only `\Draft` copies
/// in the Drafts folder are touched.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_delete_draft(
    caller: WebviewWindow,
    account: String,
    message_id: String,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_delete_draft")?;
    let outcome = async {
        let account = load_account(&account).await?;
        runtime().engine.delete_draft(&account, &message_id).await
    }
    .await;
    log("delete_draft", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Searches one folder on the server by subject, sender and text.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_search(
    caller: WebviewWindow,
    account: String,
    folder: String,
    query: String,
) -> Reply<Vec<MailMessageV1>> {
    // Searches have their own permits and their own connection (T-777), so a
    // slow server search never makes opening a message or a folder "busy".
    let _permit = gate_on(&caller, "mail_search", &SEARCH_ADMISSION)?;
    let started = std::time::Instant::now();
    let mut kind = "unknown";
    let outcome = async {
        let account = load_account(&account).await?;
        kind = account_kind(&account.auth);
        let found = runtime().engine.search(&account, &folder, &query).await?;
        Ok::<_, MailError>(found.iter().map(message_out).collect())
    }
    .await;
    log_ms("search", outcome.is_ok(), started);
    if let Err(error) = &outcome {
        write_diagnostic(format_args!("{}", search_failed_line(kind, *error)));
    }
    outcome.map_err(Into::into)
}

/// Stops the account's server search (T-777): the person left or replaced
/// it. The running search and those waiting their turn end `busy`, and the
/// search connection is released. It reads no mail, so it takes no permit
/// and is never refused as busy.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_search_stop(caller: WebviewWindow, account: String) -> Reply<()> {
    authorized(&caller, "mail_search_stop")?;
    admission(crate::private_window::private_in_front(), enabled())?;
    let outcome = if mail::id_ok(&account) {
        runtime().engine.stop_search(&account).await;
        Ok(())
    } else {
        Err(MailError::InvalidInput)
    };
    log("search_stop", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Addresses from cached mail that match what is being typed, best first.
/// Reads only the local cache: no network, bounded rows and results.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_contacts(
    caller: WebviewWindow,
    prefix: String,
    limit: u32,
) -> Reply<Vec<MailContactV1>> {
    let _permit = gate(&caller, "mail_contacts")?;
    let outcome = async {
        let limit = limit.clamp(1, zephium_store::mail_cache::MAX_CONTACT_RESULTS);
        let wanted = prefix.clone();
        let found = db(move |cache| cache.contacts(&wanted, limit)).await?;
        let learned = found
            .into_iter()
            .map(|contact| MailContactV1 {
                name: contact.name,
                email: contact.email,
            })
            .collect();
        Ok::<_, MailError>(merge_contacts(
            &saved_contacts(),
            learned,
            &prefix,
            limit as usize,
        ))
    }
    .await;
    log("contacts", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The contacts saved by hand (T-703), in the person's order.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_saved_contacts(caller: WebviewWindow) -> Reply<Vec<MailContactV1>> {
    let _permit = gate(&caller, "mail_saved_contacts")?;
    Ok(saved_contacts()
        .into_iter()
        .map(|contact| MailContactV1 {
            name: contact.name,
            email: contact.email,
        })
        .collect())
}

/// Replaces the saved contacts. A bad address, a name with a line break or
/// a list over 500 entries or 56 KiB is refused whole.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_set_saved_contacts(
    caller: WebviewWindow,
    contacts: Vec<MailContactV1>,
) -> Reply<()> {
    use zephium_core::ports::store::Store;
    let _permit = gate(&caller, "mail_set_saved_contacts")?;
    let outcome = (|| {
        if contacts.len() > zephium_mail::address_book::MAX_SAVED_CONTACTS {
            return Err(MailError::TooLarge);
        }
        let list: Vec<zephium_mail::address_book::SavedContact> = contacts
            .into_iter()
            .map(|contact| zephium_mail::address_book::SavedContact {
                name: contact.name,
                email: contact.email,
            })
            .collect();
        let json = zephium_mail::address_book::serialize_contacts(&list)?;
        let _guard = CONTACTS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if APP_STORE
            .get()
            .is_some_and(|store| store.set_app_setting(SETTING_CONTACTS.to_owned(), json))
        {
            Ok(())
        } else {
            Err(MailError::Busy)
        }
    })();
    log("set_saved_contacts", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Serializes the read-modify-write of the saved searches.
static SAVED_SEARCHES_LOCK: Mutex<()> = Mutex::new(());

/// The searches saved as sidebar folders (T-701), in the person's order.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_saved_searches(caller: WebviewWindow) -> Reply<Vec<MailSavedSearchV1>> {
    use zephium_core::ports::store::Store;
    let _permit = gate(&caller, "mail_saved_searches")?;
    Ok(APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_SAVED_SEARCHES))
        .map(|json| zephium_mail::saved_search::parse_searches(&json))
        .unwrap_or_default()
        .into_iter()
        .map(MailSavedSearchV1::from)
        .collect())
}

/// Replaces the saved searches. A bad id or name, a search with neither a
/// query nor a filter, or a list over 30 entries or 32 KiB is refused whole.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_set_saved_searches(
    caller: WebviewWindow,
    searches: Vec<MailSavedSearchV1>,
) -> Reply<()> {
    use zephium_core::ports::store::Store;
    let _permit = gate(&caller, "mail_set_saved_searches")?;
    let outcome = (|| {
        if searches.len() > zephium_mail::saved_search::MAX_SAVED_SEARCHES {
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

/// One account's rules, in the order they run.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_rules(caller: WebviewWindow, account: String) -> Reply<Vec<MailRuleV1>> {
    let _permit = gate(&caller, "mail_rules")?;
    let outcome = async {
        let account = load_account(&account).await?;
        Ok::<_, MailError>(rules_of(&account.id).iter().map(rule_out).collect())
    }
    .await;
    log("rules_read", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Replaces one account's rules. Invalid or oversized lists are refused whole.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_set_rules(
    caller: WebviewWindow,
    account: String,
    rules: Vec<MailRuleV1>,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_set_rules")?;
    let outcome = async {
        let account = load_account(&account).await?;
        if rules.len() > zephium_mail::rules::MAX_RULES_PER_ACCOUNT {
            return Err(MailError::TooLarge);
        }
        let rules: Vec<Rule> = rules.iter().map(rule_in).collect();
        store_rules(&account.id, rules)
    }
    .await;
    log("set_rules", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Parses a `mailto:` link for a compose window (RFC 6068, bounded; a link
/// with a line break in a header field or an address that is not plain is
/// refused). Used for links inside a message.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_parse_mailto(caller: WebviewWindow, url: String) -> Reply<MailtoV1> {
    let _permit = gate(&caller, "mail_parse_mailto")?;
    let outcome = zephium_mail::mailto::parse(&url).map(mailto_out);
    log("parse_mailto", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// True for a `mailto:` link the person clicked in a page: the one kind of
/// external-app request Mail may take over.
pub(crate) fn is_mailto_request(event: &zephium_core::ports::engine::EngineEvent) -> bool {
    use zephium_core::ports::engine::EngineEvent;
    matches!(
        event,
        EngineEvent::ExternalAppRequested { url, user_gesture: true, .. }
            if zephium_mail::mailto::is_mailto(url)
    )
}

/// Routes a clicked `mailto:` link to Zephium's compose when Mail is on and an
/// account exists and the link parses. Otherwise `fallback` gets the event
/// back unchanged, so the usual "open in another application" card appears.
pub(crate) fn route_mailto(
    app: tauri::AppHandle,
    event: zephium_core::ports::engine::EngineEvent,
    fallback: impl FnOnce(zephium_core::ports::engine::EngineEvent) + Send + 'static,
) {
    use zephium_core::ports::engine::EngineEvent;
    tauri::async_runtime::spawn(async move {
        let handled = match &event {
            EngineEvent::ExternalAppRequested { url, .. } => open_mailto(&app, url).await,
            _ => false,
        };
        log("mailto", handled);
        if !handled {
            fallback(event);
        }
    });
}

/// The `mailto:` link typed into the address bar, trimmed, or `None` for any
/// other input. A typed link is taken over like a clicked one; it never
/// loads in the tab.
pub(crate) fn typed_mailto(input: &str) -> Option<&str> {
    let link = input.trim();
    zephium_mail::mailto::is_mailto(link).then_some(link)
}

/// The event a typed `mailto:` link stands for: the same request a clicked
/// link makes, so Mail takes it over and anything else falls back to the
/// usual "open in another application" answer for that tab.
pub(crate) fn typed_mailto_event(
    tab: zephium_core::ids::ItemId,
    link: &str,
) -> zephium_core::ports::engine::EngineEvent {
    zephium_core::ports::engine::EngineEvent::ExternalAppRequested {
        id: tab,
        url: link.to_owned(),
        app: None,
        user_gesture: true,
        initiator: zephium_core::navigation::AppLinkSource::Page,
    }
}

async fn open_mailto(app: &tauri::AppHandle, url: &str) -> bool {
    // Private windows never open Mail compose; let the shell handle the link.
    if crate::private_window::private_in_front() || shutdown_started(app) || !enabled() {
        return false;
    }
    let Ok(parsed) = zephium_mail::mailto::parse(url) else {
        return false;
    };
    match db(|cache| cache.accounts()).await {
        Ok(accounts) if !accounts.is_empty() => {}
        _ => return false,
    }
    let request = MailComposeRequested {
        mailto: mailto_out(parsed),
    };
    if !try_emit_to_privileged(app, MAIN_LABEL, EVENT_COMPOSE, &request) {
        return false;
    }
    let _ = execute_command(app, "mode.mail");
    true
}

/// Fork (T-710, DEC-066): new Inbox mail announced to the frame, kept here so
/// a toast's Mark all read button acts on exactly the batch it counted. Only
/// UID ranges are kept; the toast itself shows a count and nothing else.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Arrival {
    account: String,
    folder: String,
    validity: u32,
    /// First new UID; the range ends before `end`.
    first: u32,
    end: u32,
    /// Messages the `NewMail` event announced for this range.
    count: u32,
}

/// Arrivals kept while no toast took them.
const MAX_ARRIVALS: usize = 64;
/// UIDs one Mark all read sets, newest first; a larger range keeps its newest.
const MAX_BATCH_UIDS: usize = 1000;

static ARRIVALS: Mutex<Vec<Arrival>> = Mutex::new(Vec::new());

/// The range a `NewMail` refresh announced, when UIDVALIDITY held and both
/// UIDNEXT values are known.
fn arrival_range(
    account: &str,
    folder: &str,
    old: &MailFolderRecord,
    now: &mail::Folder,
    count: u32,
) -> Option<Arrival> {
    let (Some(first), Some(end)) = (old.uid_next, now.uid_next) else {
        return None;
    };
    let validity = now.uid_validity?;
    if old.uid_validity != Some(validity) || end <= first || count == 0 || first == 0 {
        return None;
    }
    Some(Arrival {
        account: account.to_owned(),
        folder: folder.to_owned(),
        validity,
        first,
        end,
        count,
    })
}

fn note_arrival(arrival: Arrival) {
    if let Ok(mut kept) = ARRIVALS.lock() {
        push_arrival(&mut kept, arrival);
    }
}

fn push_arrival(kept: &mut Vec<Arrival>, arrival: Arrival) {
    if kept.len() >= MAX_ARRIVALS {
        kept.remove(0);
    }
    kept.push(arrival);
}

/// Takes the newest arrivals that add up to the `count` the frame's toast
/// shows. Older ones were never shown in a toast (Mail was in front, or
/// alerts were off) and are dropped, so a button never reaches them.
pub(crate) fn take_arrivals(count: u32) -> Vec<Arrival> {
    let Ok(mut kept) = ARRIVALS.lock() else {
        return Vec::new();
    };
    split_batch(std::mem::take(&mut *kept), count)
}

fn split_batch(kept: Vec<Arrival>, count: u32) -> Vec<Arrival> {
    let mut batch = Vec::new();
    let mut counted = 0u32;
    for arrival in kept.into_iter().rev() {
        if counted >= count {
            break;
        }
        counted = counted.saturating_add(arrival.count);
        batch.push(arrival);
    }
    batch
}

/// The UIDs a batch marks, grouped by account and folder, newest first and
/// at most [`MAX_BATCH_UIDS`] in all.
fn batch_uids(batch: &[Arrival]) -> Vec<(String, String, u32, Vec<u32>)> {
    let mut groups: Vec<(String, String, u32, Vec<u32>)> = Vec::new();
    let mut left = MAX_BATCH_UIDS;
    for arrival in batch {
        if left == 0 {
            break;
        }
        let uids: Vec<u32> = (arrival.first..arrival.end).rev().take(left).collect();
        left -= uids.len();
        match groups.iter_mut().find(|(account, folder, validity, _)| {
            *account == arrival.account
                && *folder == arrival.folder
                && *validity == arrival.validity
        }) {
            Some((_, _, _, known)) => known.extend(uids),
            None => groups.push((
                arrival.account.clone(),
                arrival.folder.clone(),
                arrival.validity,
                uids,
            )),
        }
    }
    for (_, _, _, uids) in &mut groups {
        uids.sort_unstable();
        uids.dedup();
    }
    groups
}

/// A toast's Mark all read: marks exactly its batch read on the server, then
/// reads the folders again so the badge follows. Refused while a private
/// window is in front, while Mail is off, or when UIDVALIDITY changed since.
pub(crate) fn mark_batch_read_from_toast(app: &tauri::AppHandle, batch: &[Arrival]) {
    if crate::private_window::private_in_front() || shutdown_started(app) || !enabled() {
        return;
    }
    let groups = batch_uids(batch);
    if groups.is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let runtime = runtime();
        let mut done = true;
        for (account_id, folder, validity, uids) in groups {
            let Ok(account) = load_account(&account_id).await else {
                done = false;
                continue;
            };
            let (id, path) = (account.id.clone(), folder.clone());
            let saved = db(move |cache| cache.folders(&id))
                .await
                .ok()
                .and_then(|folders| folders.into_iter().find(|known| known.path == path));
            if saved.and_then(|known| known.uid_validity) != Some(validity) {
                done = false;
                continue;
            }
            for chunk in uids.chunks(zephium_mail::imap::MAX_UIDS_PER_COMMAND) {
                let marked = runtime
                    .engine
                    .set_flag(&account, &folder, chunk, FlagKind::Seen, true)
                    .await;
                done &= marked.is_ok();
                if marked.is_ok() {
                    let (id, path, chunk) = (account.id.clone(), folder.clone(), chunk.to_vec());
                    let _ =
                        db(move |cache| cache.update_flag_bit(&id, &path, &chunk, FLAG_SEEN, true))
                            .await;
                }
            }
            let _ = refresh_folders(&app, &runtime, &account).await;
        }
        log("toast_mark_read", done);
    });
}

/// A new-mail toast was clicked: asks Mail to show the inboxes and switches to
/// the Mail mode. Refused while a private window is in front.
pub(crate) fn show_inbox_from_toast(app: &tauri::AppHandle) {
    if crate::private_window::private_in_front() || shutdown_started(app) || !enabled() {
        return;
    }
    emit_to_privileged(
        app,
        MAIN_LABEL,
        EVENT_SHOW_INBOX,
        &MailShowInbox { version: 1 },
    );
    let _ = execute_command(app, "mode.mail");
}

/// Starts or stops watching an account's inbox for new mail. The watcher
/// announces changes through `zephium:mail-changed`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_watch(caller: WebviewWindow, account: String, on: bool) -> Reply<()> {
    let _permit = gate(&caller, "mail_watch")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        let account = load_account(&account).await?;
        let runtime = runtime();
        if on {
            // The backend already watches every account; this is idempotent,
            // except that asking again revives a watcher stopped on a refusal.
            set_sign_in_failed(&app, &runtime, &account.id, false);
            start_watcher(&app, &runtime, &account.id, false)?;
        } else {
            stop_watchers(&runtime, &[account.id]);
        }
        Ok::<_, MailError>(())
    }
    .await;
    log("watch", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Makes `folder` the one extra folder the account's IDLE watcher follows, so
/// new mail in it arrives without a refresh (T-408). `None`, or the Inbox,
/// stops it. Refused while a private window is in front or Mail is off.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_watch_folder(
    caller: WebviewWindow,
    account: String,
    folder: Option<String>,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_watch_folder")?;
    let app = caller.app_handle().clone();
    let outcome = async {
        let watched = watched_folder_input(folder)?;
        let account = load_account(&account).await?;
        let runtime = runtime();
        {
            let mut open = runtime
                .open_folders
                .lock()
                .map_err(|_| MailError::Internal)?;
            match watched {
                Some(path) => open.insert(account.id.clone(), path),
                None => open.remove(&account.id),
            };
        }
        let allowed =
            enabled() && !shutdown_started(&app) && !crate::private_window::private_in_front();
        apply_folder_watch(&app, &runtime, &account.id, allowed);
        Ok::<_, MailError>(())
    }
    .await;
    log("watch_folder", outcome.is_ok());
    outcome.map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_not_found_drops_the_saved_message() {
        assert!(drops_cached(&MailError::NotFound));
        for error in [
            MailError::Offline,
            MailError::Timeout,
            MailError::Tls,
            MailError::Busy,
            MailError::Protocol,
            MailError::ServerRejected,
            MailError::TooLarge,
            MailError::Internal,
            MailError::InvalidInput,
        ] {
            assert!(!drops_cached(&error));
        }
    }

    #[test]
    fn a_page_prunes_only_the_range_the_server_answered_for() {
        assert_eq!(answered_range(&[9, 7], None, Some(7), 20), Some((7, 9)));
        assert_eq!(answered_range(&[5, 3], Some(7), None, 20), Some((1, 6)));
        assert_eq!(
            answered_range(&[], Some(900), Some(400), 20),
            Some((400, 899))
        );
        assert_eq!(answered_range(&[], None, None, 0), Some((1, u32::MAX)));
        assert_eq!(answered_range(&[], None, Some(400), 20), None);
    }

    #[test]
    fn a_mail_refusal_reads_as_a_calendar_refusal() {
        use zephium_calendar::CalendarError as Calendar;
        assert!(matches!(
            calendar_refusal(MailErrorV1::InvalidInput),
            Calendar::InvalidInput
        ));
        assert!(matches!(
            calendar_refusal(MailErrorV1::TooLarge),
            Calendar::TooLarge
        ));
        assert!(matches!(
            calendar_refusal(MailErrorV1::Offline),
            Calendar::Network
        ));
        assert!(matches!(
            calendar_refusal(MailErrorV1::Busy),
            Calendar::Limit
        ));
        assert!(matches!(
            calendar_refusal(MailErrorV1::Private),
            Calendar::Unsupported
        ));
        assert!(matches!(
            calendar_refusal(MailErrorV1::Internal),
            Calendar::Server
        ));
    }

    #[test]
    fn an_address_is_taken_ignoring_case_and_surrounding_spaces() {
        let existing = ["Reynan@Outlook.com", "other@example.org"];
        assert!(address_taken(existing, "reynan@outlook.com"));
        assert!(address_taken(existing, "  REYNAN@OUTLOOK.COM "));
        assert!(address_taken(["  a@b.c "], "a@b.c"));
        assert!(!address_taken(existing, "someone@outlook.com"));
        assert!(!address_taken(existing, "reynan@outlook.co"));
        assert!(!address_taken([], "reynan@outlook.com"));
    }

    #[test]
    fn a_draft_attachment_goes_back_with_a_name_and_type_within_the_compose_cap() {
        assert_eq!(
            draft_attachment("report.pdf", "application/pdf", b"%PDF").unwrap(),
            ("report.pdf".to_owned(), "application/pdf".to_owned())
        );
        assert_eq!(
            draft_attachment(" ", "", b"x").unwrap(),
            (
                "attachment".to_owned(),
                "application/octet-stream".to_owned()
            )
        );
        let big = vec![0_u8; MAX_DRAFT_ATTACHMENT_BYTES + 1];
        assert!(matches!(
            draft_attachment("big.bin", "application/octet-stream", &big),
            Err(MailError::TooLarge)
        ));
    }

    fn folder(path: &str, uid_next: u32, unread: u32, total: u32) -> mail::Folder {
        mail::Folder {
            path: path.into(),
            name: path.into(),
            delimiter: Some('/'),
            role: if path == "INBOX" {
                FolderRole::Inbox
            } else {
                FolderRole::Other
            },
            special_use: false,
            unread,
            total,
            uid_validity: Some(1),
            uid_next: Some(uid_next),
            highest_modseq: None,
            selectable: true,
            counts_known: true,
        }
    }

    fn record(path: &str, uid_next: u32, unread: u32, total: u32) -> MailFolderRecord {
        MailFolderRecord {
            path: path.into(),
            name: path.into(),
            delimiter: None,
            role: "other".into(),
            unread,
            total,
            uid_validity: Some(1),
            uid_next: Some(uid_next),
            highest_modseq: None,
            selectable: true,
        }
    }

    #[test]
    fn a_higher_uidnext_on_the_inbox_is_new_mail_and_other_moves_are_counts() {
        let before = [record("INBOX", 10, 1, 9), record("Archive", 4, 0, 3)];
        let new_mail = [folder("INBOX", 13, 4, 12), folder("Archive", 4, 0, 3)];
        assert_eq!(
            classify(&before, &new_mail),
            Some((MailChangeKindV1::NewMail, "INBOX".into(), 4, 3))
        );
        let read_one = [folder("INBOX", 10, 0, 9), folder("Archive", 4, 0, 3)];
        assert_eq!(
            classify(&before, &read_one),
            Some((MailChangeKindV1::Counts, "INBOX".into(), 0, 0))
        );
        let same = [folder("INBOX", 10, 1, 9), folder("Archive", 4, 0, 3)];
        assert_eq!(classify(&before, &same), None);
        let archive_grew = [folder("INBOX", 10, 1, 9), folder("Archive", 6, 0, 5)];
        assert_eq!(
            classify(&before, &archive_grew),
            Some((MailChangeKindV1::Counts, "Archive".into(), 0, 0)),
            "only the inbox raises NewMail"
        );
        assert_eq!(classify(&[], &new_mail), None);
    }

    #[test]
    fn an_arrival_is_the_announced_uid_range_and_needs_a_steady_uidvalidity() {
        let old = record("INBOX", 10, 1, 9);
        let now = folder("INBOX", 13, 4, 12);
        let arrival = arrival_range("acc-1", "INBOX", &old, &now, 3).expect("range");
        assert_eq!((arrival.first, arrival.end, arrival.count), (10, 13, 3));
        let mut reset = now.clone();
        reset.uid_validity = Some(2);
        assert_eq!(arrival_range("acc-1", "INBOX", &old, &reset, 3), None);
        assert_eq!(
            arrival_range("acc-1", "INBOX", &old, &folder("INBOX", 10, 1, 9), 3),
            None
        );
        let mut unknown = now.clone();
        unknown.uid_next = None;
        assert_eq!(arrival_range("acc-1", "INBOX", &old, &unknown, 3), None);
        assert_eq!(arrival_range("acc-1", "INBOX", &old, &now, 0), None);
    }

    fn arrival(account: &str, first: u32, end: u32, count: u32) -> Arrival {
        Arrival {
            account: account.into(),
            folder: "INBOX".into(),
            validity: 1,
            first,
            end,
            count,
        }
    }

    #[test]
    fn a_toast_takes_the_newest_arrivals_its_count_adds_up_to_and_drops_older_ones() {
        let kept = vec![
            arrival("acc-1", 1, 3, 2),
            arrival("acc-1", 3, 4, 1),
            arrival("acc-2", 7, 9, 2),
        ];
        assert_eq!(
            split_batch(kept.clone(), 3),
            vec![arrival("acc-2", 7, 9, 2), arrival("acc-1", 3, 4, 1)]
        );
        assert_eq!(
            split_batch(kept.clone(), 1),
            vec![arrival("acc-2", 7, 9, 2)]
        );
        assert!(split_batch(kept, 0).is_empty());
        let mut bounded = Vec::new();
        for n in 0..(MAX_ARRIVALS as u32 + 5) {
            push_arrival(&mut bounded, arrival("acc-1", n + 1, n + 2, 1));
        }
        assert_eq!(bounded.len(), MAX_ARRIVALS);
        assert_eq!(bounded[0].first, 6, "the oldest were dropped");
    }

    #[test]
    fn a_batch_marks_its_own_uids_grouped_per_folder_and_bounded() {
        let groups = batch_uids(&[
            arrival("acc-1", 10, 13, 3),
            arrival("acc-2", 4, 5, 1),
            arrival("acc-1", 13, 14, 1),
        ]);
        assert_eq!(
            groups,
            vec![
                ("acc-1".into(), "INBOX".into(), 1, vec![10, 11, 12, 13]),
                ("acc-2".into(), "INBOX".into(), 1, vec![4]),
            ]
        );
        let huge = batch_uids(&[arrival("acc-1", 1, 5001, 5000)]);
        assert_eq!(huge[0].3.len(), MAX_BATCH_UIDS);
        assert_eq!(huge[0].3.last(), Some(&5000), "the newest are kept");
    }

    #[test]
    fn saved_contacts_come_first_and_an_address_is_suggested_once() {
        let saved = vec![zephium_mail::address_book::SavedContact {
            name: Some("Ann Saved".into()),
            email: "ann@example.org".into(),
        }];
        let learned = vec![
            MailContactV1 {
                name: Some("Ann From Mail".into()),
                email: "ANN@example.org".into(),
            },
            MailContactV1 {
                name: None,
                email: "anna@example.org".into(),
            },
        ];
        let merged = merge_contacts(&saved, learned.clone(), "ann", 10);
        assert_eq!(
            merged.iter().map(|c| c.email.as_str()).collect::<Vec<_>>(),
            ["ann@example.org", "anna@example.org"]
        );
        assert_eq!(merged[0].name.as_deref(), Some("Ann Saved"));
        assert_eq!(merge_contacts(&saved, learned, "ann", 1).len(), 1);
    }

    #[test]
    fn a_saved_mail_search_takes_the_same_operators_as_the_server() {
        let filter = search_filter("bill from:ann has:attachment after:2024-01-01").unwrap();
        assert_eq!(filter.text, ["bill"]);
        assert_eq!(filter.from, ["ann"]);
        assert!(filter.has_attachment);
        assert_eq!(filter.after, Some(1_704_067_200));
        assert_eq!(filter.before, None);
        assert_eq!(search_filter("\"\"").unwrap_err(), MailError::InvalidInput);
    }

    #[test]
    fn only_a_fresh_drop_path_may_be_read_for_an_attachment() {
        let dropped = std::path::PathBuf::from(r"C:\Users\me\Pictures\shot.png");
        let other = std::path::PathBuf::from(r"C:\Users\me\secret.txt");
        note_dropped(std::slice::from_ref(&dropped));
        let now = std::time::Instant::now();
        assert!(dropped_recently(&dropped, now));
        assert!(
            !dropped_recently(&other, now),
            "a path that was not dropped"
        );
        assert!(
            !dropped_recently(&dropped, now + DROP_TTL + Duration::from_secs(1)),
            "a stale drop"
        );
        // A later drop replaces the earlier one.
        note_dropped(std::slice::from_ref(&other));
        assert!(!dropped_recently(&dropped, now));
        let many: Vec<_> = (0..40)
            .map(|n| std::path::PathBuf::from(format!("f{n}")))
            .collect();
        note_dropped(&many);
        assert!(dropped_recently(&many[MAX_DROPPED_PATHS - 1], now));
        assert!(!dropped_recently(&many[MAX_DROPPED_PATHS], now));
        note_dropped(&[]);
    }

    #[test]
    fn a_dropped_file_gets_a_content_type_by_its_extension() {
        assert_eq!(content_type_for("Shot.PNG"), "image/png");
        assert_eq!(content_type_for("report.pdf"), "application/pdf");
        assert_eq!(
            content_type_for("archive.tar.gz"),
            "application/octet-stream"
        );
        assert_eq!(content_type_for("README"), "application/octet-stream");
    }

    fn label(path: &str) -> mail::Folder {
        mail::Folder {
            counts_known: false,
            unread: 0,
            total: 0,
            uid_validity: None,
            uid_next: None,
            ..folder(path, 0, 0, 0)
        }
    }

    fn counted(path: &str, unread: u32, total: u32) -> mail::FolderCounts {
        mail::FolderCounts {
            path: path.into(),
            unread,
            total,
            uid_validity: Some(9),
            uid_next: Some(total + 1),
            highest_modseq: None,
        }
    }

    #[test]
    fn labels_listed_without_counts_keep_the_saved_counts_and_uidvalidity() {
        let saved = [record("INBOX", 10, 1, 9), record("Label/a", 7, 2, 6)];
        let mut live = [
            folder("INBOX", 11, 2, 10),
            label("Label/a"),
            label("Label/new"),
        ];
        keep_saved_counts(&mut live, &saved);
        // A counted folder keeps its fresh figures.
        assert_eq!(
            (live[0].unread, live[0].total, live[0].uid_next),
            (2, 10, Some(11))
        );
        // A label takes what was saved, UIDVALIDITY included, and still says
        // its counts are not fresh.
        assert_eq!((live[1].unread, live[1].total), (2, 6));
        assert_eq!((live[1].uid_validity, live[1].uid_next), (Some(1), Some(7)));
        assert!(!live[1].counts_known);
        // A label never saved stays empty until its counts arrive.
        assert_eq!((live[2].unread, live[2].uid_validity), (0, None));
        // Nothing moved, so nothing is announced.
        assert_eq!(classify(&saved, &live[1..2]), None);
        assert_eq!(uncounted(&live), ids(&["Label/a", "Label/new"]));
        let dto = folder_out(&live[1]);
        assert!(!dto.counts_known);
        assert!(folder_out(&live[0]).counts_known);
    }

    #[test]
    fn a_recount_after_a_move_never_hides_new_mail() {
        let mut records = [record("INBOX", 10, 1, 9), record("Label/a", 7, 2, 6)];
        // The server already has a mail (UIDNEXT 13) nobody was told about.
        apply_saved_totals(
            &mut records,
            &[counted("INBOX", 2, 12), counted("Label/gone", 1, 1)],
        );
        assert_eq!((records[0].unread, records[0].total), (2, 12));
        assert_eq!((records[1].unread, records[1].total), (2, 6));
        // The next refresh still sees it as new.
        assert_eq!(
            classify(&records, &[folder("INBOX", 13, 2, 12)]),
            Some((MailChangeKindV1::NewMail, "INBOX".into(), 2, 3))
        );
    }

    #[test]
    fn saved_folders_take_the_counts_read_later_and_skip_a_removed_one() {
        let mut records = [record("INBOX", 10, 1, 9), record("Label/a", 7, 2, 6)];
        apply_saved_counts(
            &mut records,
            &[counted("Label/a", 3, 8), counted("Label/gone", 1, 1)],
        );
        assert_eq!((records[1].unread, records[1].total), (3, 8));
        assert_eq!(
            (records[1].uid_validity, records[1].uid_next),
            (Some(9), Some(9))
        );
        assert_eq!((records[0].unread, records[0].total), (1, 9));
    }

    #[test]
    fn a_folder_reads_counts_known_false_until_its_background_read_ends() {
        let pending = PendingCounts::default();
        let mut folders = [
            folder_from_record(&record("INBOX", 1, 0, 0)),
            folder_from_record(&record("Label/a", 1, 0, 0)),
        ];
        assert!(!pending.begin("acc", &[]), "nothing to read starts nothing");
        assert!(pending.begin("acc", &ids(&["Label/a"])));
        assert!(
            !pending.begin("acc", &ids(&["Label/a"])),
            "one read per account"
        );
        pending.mark("acc", &mut folders);
        assert!(folders[0].counts_known);
        assert!(!folders[1].counts_known);
        let mut other = [folder_from_record(&record("Label/a", 1, 0, 0))];
        pending.mark("other", &mut other);
        assert!(other[0].counts_known, "another account is not affected");
        pending.finish("acc");
        let mut after = [folder_from_record(&record("Label/a", 1, 0, 0))];
        pending.mark("acc", &mut after);
        assert!(after[0].counts_known);
        assert!(
            pending.begin("acc", &ids(&["Label/a"])),
            "a later read may start"
        );
    }

    #[test]
    fn the_background_read_saves_and_announces_once_and_releases_the_account() {
        let pending = PendingCounts::default();
        assert!(pending.begin("acc", &ids(&["Label/a", "Label/b"])));
        let saved = std::cell::RefCell::new(Vec::new());
        let announced = std::cell::Cell::new(0);
        let outcome = tauri::async_runtime::block_on(fill_label_counts(
            &pending,
            "acc",
            || Ok(()),
            async { Ok(vec![counted("Label/a", 1, 2), counted("Label/b", 0, 0)]) },
            |counts| {
                saved.borrow_mut().extend(counts);
                async { Ok(()) }
            },
            || announced.set(announced.get() + 1),
        ));
        assert_eq!(outcome, Ok(2));
        assert_eq!(saved.borrow().len(), 2);
        assert_eq!(announced.get(), 1);
        assert!(
            pending.begin("acc", &ids(&["Label/a"])),
            "the account was released"
        );
    }

    #[test]
    fn the_background_read_is_refused_while_private_or_off_and_for_an_unknown_account() {
        for (refusal, expected) in [
            (admission(true, true), MailErrorV1::Private),
            (admission(false, false), MailErrorV1::Disabled),
        ] {
            let pending = PendingCounts::default();
            assert!(pending.begin("acc", &ids(&["Label/a"])));
            let asked = std::cell::Cell::new(false);
            let saved = std::cell::Cell::new(false);
            let announced = std::cell::Cell::new(false);
            let outcome = tauri::async_runtime::block_on(fill_label_counts(
                &pending,
                "acc",
                || refusal,
                async {
                    asked.set(true);
                    Ok(vec![counted("Label/a", 1, 1)])
                },
                |_| {
                    saved.set(true);
                    async { Ok(()) }
                },
                || announced.set(true),
            ));
            assert_eq!(outcome, Err(expected));
            assert!(!asked.get(), "the server is not asked");
            assert!(!saved.get());
            assert!(!announced.get());
            assert!(
                pending.begin("acc", &ids(&["Label/a"])),
                "the account was released"
            );
        }

        // The account vanished: the engine's refusal reaches the log as a code
        // and nothing is saved or announced.
        let pending = PendingCounts::default();
        assert!(pending.begin("acc", &ids(&["Label/a"])));
        let saved = std::cell::Cell::new(false);
        let announced = std::cell::Cell::new(false);
        let outcome = tauri::async_runtime::block_on(fill_label_counts(
            &pending,
            "acc",
            || Ok(()),
            async { Err(MailError::NotFound) },
            |_| {
                saved.set(true);
                async { Ok(()) }
            },
            || announced.set(true),
        ));
        assert_eq!(outcome, Err(MailErrorV1::NotFound));
        assert!(!saved.get());
        assert!(!announced.get());

        // A private window that came to the front while the counts were read:
        // they are dropped, not saved, and nothing is announced.
        let pending = PendingCounts::default();
        assert!(pending.begin("acc", &ids(&["Label/a"])));
        let calls = std::cell::Cell::new(0);
        let saved = std::cell::Cell::new(false);
        let announced = std::cell::Cell::new(false);
        let outcome = tauri::async_runtime::block_on(fill_label_counts(
            &pending,
            "acc",
            || {
                calls.set(calls.get() + 1);
                admission(calls.get() > 1, true)
            },
            async { Ok(vec![counted("Label/a", 1, 1)]) },
            |_| {
                saved.set(true);
                async { Ok(()) }
            },
            || announced.set(true),
        ));
        assert_eq!(outcome, Err(MailErrorV1::Private));
        assert!(!saved.get(), "dropped, not saved");
        assert!(!announced.get());
        assert!(pending.begin("acc", &ids(&["Label/a"])));
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn every_account_gets_a_watcher_at_start_and_none_is_doubled() {
        let none = std::collections::HashSet::new();
        let (start, stop) = watcher_plan(true, &none, &ids(&["a", "b"]), &none);
        assert_eq!((start, stop), (ids(&["a", "b"]), Vec::new()));
        let running: std::collections::HashSet<String> = ids(&["a"]).into_iter().collect();
        let (start, stop) = watcher_plan(true, &running, &ids(&["a", "b"]), &none);
        assert_eq!((start, stop), (ids(&["b"]), Vec::new()));
    }

    #[test]
    fn switching_mail_off_stops_every_watcher_and_on_restarts_them() {
        let running: std::collections::HashSet<String> = ids(&["b", "a"]).into_iter().collect();
        let none = std::collections::HashSet::new();
        let (start, stop) = watcher_plan(false, &running, &ids(&["a", "b", "c"]), &none);
        assert_eq!((start, stop), (Vec::new(), ids(&["a", "b"])));
        let (start, stop) = watcher_plan(
            true,
            &std::collections::HashSet::new(),
            &ids(&["a", "b"]),
            &none,
        );
        assert_eq!((start, stop), (ids(&["a", "b"]), Vec::new()));
    }

    #[test]
    fn a_removed_accounts_watcher_stops() {
        let running: std::collections::HashSet<String> = ids(&["a", "gone"]).into_iter().collect();
        let none = std::collections::HashSet::new();
        let (start, stop) = watcher_plan(true, &running, &ids(&["a"]), &none);
        assert_eq!((start, stop), (Vec::new(), ids(&["gone"])));
    }

    #[test]
    fn an_account_whose_sign_in_was_refused_is_not_restarted_by_the_supervisor() {
        let none = std::collections::HashSet::new();
        let blocked: std::collections::HashSet<String> = ids(&["b"]).into_iter().collect();
        let (start, stop) = watcher_plan(true, &none, &ids(&["a", "b"]), &blocked);
        assert_eq!((start, stop), (ids(&["a"]), Vec::new()));
    }

    #[test]
    fn failed_watchers_back_off_up_to_an_hour_and_a_refused_sign_in_stops_them() {
        let mut backoff = 5;
        let mut waits = Vec::new();
        for _ in 0..12 {
            let WatchStep::Retry { wait, next } = watch_failure(MailError::Offline, backoff, false)
            else {
                panic!("a network failure retries");
            };
            waits.push(wait.as_secs());
            backoff = next;
        }
        assert_eq!(waits[..4], [5, 10, 20, 40]);
        assert_eq!(*waits.last().expect("waits"), WATCH_BACKOFF_CAP);
        assert!(waits.windows(2).all(|pair| pair[0] <= pair[1]));
        for error in [MailError::AuthFailed, MailError::Credentials] {
            assert_eq!(watch_failure(error, 5, false), WatchStep::StopSignIn);
        }
        // A provider's first refusal is asked about once more, a login that
        // cannot be read at all is not (T-1259).
        assert_eq!(
            watch_failure(MailError::AuthFailed, 5, true),
            WatchStep::Retry {
                wait: SECOND_SIGN_IN,
                next: 5
            }
        );
        assert_eq!(
            watch_failure(MailError::Credentials, 5, true),
            WatchStep::StopSignIn
        );
        for error in [MailError::Timeout, MailError::Tls, MailError::Protocol] {
            assert!(matches!(
                watch_failure(error, 5, false),
                WatchStep::Retry { .. }
            ));
        }
    }

    #[test]
    fn a_renewal_or_failed_wait_reads_the_folder_again_before_the_next_wait() {
        // T-811: mail that came while no IDLE listened must still be found.
        assert!(recheck_after_watch(&Ok(WatchOutcome::Idle)));
        for error in [
            MailError::Offline,
            MailError::Timeout,
            MailError::Protocol,
            MailError::AuthFailed,
        ] {
            assert!(recheck_after_watch(&Err(error)));
        }
        // A change is read at once, a stop ends the watcher, and a server
        // without IDLE is polled after every read anyway.
        assert!(!recheck_after_watch(&Ok(WatchOutcome::Changed)));
        assert!(!recheck_after_watch(&Ok(WatchOutcome::Stopped)));
        assert!(!recheck_after_watch(&Err(MailError::Unsupported)));
        // A silently dropped connection is noticed within minutes, not the
        // half hour a server allows.
        assert!(zephium_mail::limits::IDLE_RENEW <= Duration::from_secs(5 * 60));
    }

    #[test]
    fn cached_search_refuses_bad_scope_and_query_before_reading() {
        // The gate runs first: private and off refuse before any input check.
        assert_eq!(admission(true, true), Err(MailErrorV1::Private));
        assert_eq!(admission(false, false), Err(MailErrorV1::Disabled));
        assert_eq!(admission(false, true), Ok(()));
        for bad in ["", "   ", "\t\n"] {
            assert_eq!(
                cached_query_input(bad).map_err(MailErrorV1::from),
                Err(MailErrorV1::InvalidInput),
                "query {bad:?}"
            );
        }
        let too_long = "q".repeat(CACHED_QUERY_CHARS + 1);
        assert_eq!(
            cached_query_input(&too_long).map_err(MailErrorV1::from),
            Err(MailErrorV1::InvalidInput)
        );
        let longest = "q".repeat(CACHED_QUERY_CHARS);
        assert_eq!(
            cached_query_input(&longest)
                .map(str::len)
                .map_err(MailErrorV1::from),
            Ok(CACHED_QUERY_CHARS)
        );
        assert_eq!(
            cached_query_input("  invoice  ").map_err(MailErrorV1::from),
            Ok("invoice")
        );
        // Search syntax is data here: the store quotes every term.
        assert!(cached_query_input("NEAR(\"x\" * OR)").is_ok());
        for (account, folder) in [
            (Some("bad id!"), None),
            (None, Some("a\u{7}b")),
            (Some(""), None),
        ] {
            assert_eq!(
                cached_scope_input(account, folder).map_err(MailErrorV1::from),
                Err(MailErrorV1::InvalidInput),
                "scope {account:?} {folder:?}"
            );
        }
        for (account, folder) in [(Some("a1"), Some("INBOX")), (None, None)] {
            assert_eq!(
                cached_scope_input(account, folder).map_err(MailErrorV1::from),
                Ok(())
            );
        }
    }

    #[test]
    fn a_cached_search_page_carries_saved_headers_and_never_pages() {
        let base = message_record(&header()).expect("a header record");
        let rows: Vec<MailMessageRecord> = (1..=CACHED_SEARCH_LIMIT as u32)
            .map(|uid| MailMessageRecord {
                uid,
                ..base.clone()
            })
            .collect();
        let page = search_page(&rows);
        assert_eq!(page.total, CACHED_SEARCH_LIMIT as u32);
        assert_eq!(page.messages.len(), CACHED_SEARCH_LIMIT);
        assert!(page.from_cache);
        assert_eq!(page.next_before, None, "a search has no next page");
        let none = search_page(&[]);
        assert!(none.messages.is_empty() && none.total == 0 && none.from_cache);
    }

    #[test]
    fn server_searches_take_their_own_permits_and_leave_the_reads_theirs() {
        // T-777: every search permit held, as a search of every folder on a
        // slow server would.
        let held: Vec<_> = (0..MAX_SEARCHES_IN_FLIGHT)
            .map(|_| permit(&SEARCH_ADMISSION).expect("a search permit"))
            .collect();
        assert_eq!(permit(&SEARCH_ADMISSION).err(), Some(MailErrorV1::Busy));
        // Opening a message or listing a folder still gets in.
        assert!(permit(&ADMISSION).is_ok());
        drop(held);
        assert!(permit(&SEARCH_ADMISSION).is_ok());
    }

    #[test]
    fn only_an_unreachable_or_silent_server_lists_saved_mail_as_offline() {
        for error in [MailError::Offline, MailError::Timeout, MailError::Tls] {
            assert!(cache_fallback(error), "{error:?}");
        }
        // Busy is Zephium's own queue (T-777): the server was never asked.
        for error in [
            MailError::Busy,
            MailError::AuthFailed,
            MailError::Credentials,
            MailError::ServerRejected,
            MailError::Protocol,
            MailError::NotFound,
            MailError::InvalidInput,
        ] {
            assert!(!cache_fallback(error), "{error:?}");
        }
    }

    #[test]
    fn the_extra_watch_follows_the_open_folder_only_while_mail_may_watch() {
        let open = Some("Sent".to_owned());
        assert_eq!(wanted_folder(open.clone(), true, false), open);
        // A private window, Mail off or a refused sign-in: nothing is watched.
        assert_eq!(wanted_folder(open.clone(), false, false), None);
        assert_eq!(wanted_folder(open.clone(), true, true), None);
        assert_eq!(wanted_folder(None, true, false), None);
        // Refused while private or off, like every Mail command.
        assert_eq!(admission(true, true), Err(MailErrorV1::Private));
        assert_eq!(admission(false, false), Err(MailErrorV1::Disabled));
        assert_eq!(admission(false, true), Ok(()));
    }

    #[test]
    fn the_inbox_is_never_an_extra_folder_and_paths_are_checked() {
        assert_eq!(
            watched_folder_input(None).map_err(MailErrorV1::from),
            Ok(None)
        );
        for inbox in ["INBOX", "inbox"] {
            assert_eq!(
                watched_folder_input(Some(inbox.into())).map_err(MailErrorV1::from),
                Ok(None)
            );
        }
        assert_eq!(
            watched_folder_input(Some("Projects/Alpha".into())).map_err(MailErrorV1::from),
            Ok(Some("Projects/Alpha".into()))
        );
        let long_path = "p".repeat(zephium_mail::limits::MAX_FOLDER_NAME_BYTES + 1);
        for bad in ["", "a\rb", "INBOX\u{0}", long_path.as_str()] {
            assert_eq!(
                watched_folder_input(Some(bad.into())).map_err(MailErrorV1::from),
                Err(MailErrorV1::InvalidInput),
                "path {bad:?}"
            );
        }
    }

    #[tokio::test]
    async fn an_account_has_one_extra_watcher_and_a_replaced_one_stops() {
        let quiet = Duration::from_millis(20);
        let mut watches = HashMap::new();
        let (folder, first) =
            change_folder_watch(&mut watches, "a", Some("Sent")).expect("the watch starts");
        assert_eq!(folder, "Sent");
        // The same folder again keeps the running watcher.
        assert!(change_folder_watch(&mut watches, "a", Some("Sent")).is_none());
        assert!(tokio::time::timeout(quiet, first.notified()).await.is_err());
        // Another folder replaces it: the old one is told to stop, one remains.
        let (folder, second) =
            change_folder_watch(&mut watches, "a", Some("Drafts")).expect("the watch moves");
        assert_eq!(folder, "Drafts");
        assert!(tokio::time::timeout(quiet, first.notified()).await.is_ok());
        assert_eq!(watches.len(), 1);
        // Each account keeps its own extra watcher.
        assert!(change_folder_watch(&mut watches, "b", Some("Sent")).is_some());
        assert_eq!(watches.len(), 2);
        // No folder open any more: the watcher stops and nothing is left behind.
        assert!(change_folder_watch(&mut watches, "a", None).is_none());
        assert!(tokio::time::timeout(quiet, second.notified()).await.is_ok());
        assert!(!watches.contains_key("a"));
        assert!(change_folder_watch(&mut watches, "a", None).is_none());
        assert_eq!(watches.len(), 1);
    }

    #[test]
    fn flags_round_trip_through_the_cache_bits() {
        let flags = mail::Flags {
            seen: true,
            flagged: false,
            answered: true,
            draft: false,
            deleted: true,
        };
        assert_eq!(flag_bits(flags), FLAG_SEEN | FLAG_ANSWERED | FLAG_DELETED);
        assert_eq!(flags_from_bits(flag_bits(flags)), flags);
    }

    fn header() -> MessageHeader {
        MessageHeader {
            uid: 7,
            message_id: Some("m@x".into()),
            subject: "Hi".into(),
            from: vec![Address {
                name: Some("Ann".into()),
                email: "ann@example.com".into(),
            }],
            to: vec![Address {
                name: None,
                email: "bob@example.com".into(),
            }],
            date: Some(1_731_499_200),
            flags: mail::Flags {
                seen: true,
                ..mail::Flags::default()
            },
            size: 10,
            snippet: "hello".into(),
            references: vec!["a@x".into()],
            ..MessageHeader::default()
        }
    }

    #[test]
    fn a_header_survives_the_cache_round_trip() {
        let original = header();
        let record = message_record(&original).expect("record");
        assert_eq!(header_from_record(&record), original);
    }

    #[test]
    fn a_sealed_body_round_trips_and_holds_no_plain_text() {
        let attachment = AttachmentInfo {
            part: 0,
            filename: "a.pdf".into(),
            content_type: "application/pdf".into(),
            size: 3,
            content_id: None,
            inline: false,
            method: None,
        };
        let body = MessageBody {
            header: header(),
            reply_to: vec![Address {
                name: None,
                email: "list@example.com".into(),
            }],
            text: Some("T055 secret text".into()),
            html: Some("<p>T055 secret text</p>".into()),
            truncated: true,
            attachments: vec![attachment],
            ..MessageBody::default()
        };
        let key = CacheKey::generate().expect("key");
        let sealed = seal_body(&key, "m00", "INBOX", 7, &body).expect("sealed");
        assert!(
            !sealed
                .windows(b"T055 secret text".len())
                .any(|w| w == b"T055 secret text"),
            "sealed body must not contain plain text"
        );
        let restored = open_body(&key, "m00", "INBOX", 7, &header(), &sealed).expect("open");
        assert_eq!(restored.text, body.text);
        assert_eq!(restored.html, body.html);
        assert_eq!(restored.attachments, body.attachments);
        assert_eq!(restored.reply_to, body.reply_to);
        assert_eq!(restored.truncated, body.truncated);
    }

    #[test]
    fn a_body_sealed_for_another_message_does_not_open() {
        let body = MessageBody {
            header: header(),
            text: Some("plain".into()),
            ..MessageBody::default()
        };
        let key = CacheKey::generate().expect("key");
        let sealed = seal_body(&key, "m00", "INBOX", 7, &body).expect("sealed");
        assert!(open_body(&key, "m00", "INBOX", 8, &header(), &sealed).is_none());
        assert!(open_body(&key, "m00", "Sent", 7, &header(), &sealed).is_none());
    }

    #[test]
    fn a_cached_body_stands_in_unless_the_message_has_inline_images() {
        let attachment = |content_id: Option<&str>| AttachmentInfo {
            part: 0,
            filename: "a.pdf".into(),
            content_type: "application/pdf".into(),
            size: 3,
            content_id: content_id.map(str::to_owned),
            inline: content_id.is_some(),
            method: None,
        };
        let mut body = MessageBody {
            header: header(),
            reply_to: vec![Address {
                name: None,
                email: "list@example.com".into(),
            }],
            text: Some("plain".into()),
            html: Some("<p>x</p>".into()),
            attachments: vec![attachment(None)],
            ..MessageBody::default()
        };
        let key = CacheKey::generate().expect("key");
        let sealed = seal_body(&key, "m00", "INBOX", 7, &body).expect("sealed");
        let restored =
            open_body(&key, "m00", "INBOX", 7, &header(), &sealed).expect("cache serves it");
        assert_eq!(
            restored.reply_to[0].email, "list@example.com",
            "Reply-To is kept"
        );
        assert_eq!(restored.attachments, body.attachments);
        body.attachments.push(attachment(Some("logo@x")));
        let with_inline = seal_body(&key, "m00", "INBOX", 7, &body).expect("sealed");
        assert!(open_body(&key, "m00", "INBOX", 7, &header(), &with_inline).is_none());
        assert!(open_body(&key, "m00", "INBOX", 7, &header(), b"nope").is_none());
    }

    #[test]
    fn mail_is_refused_while_the_private_window_is_in_front() {
        assert_eq!(admission(true, true), Err(MailErrorV1::Private));
        assert_eq!(admission(true, false), Err(MailErrorV1::Private));
        assert_eq!(admission(false, false), Err(MailErrorV1::Disabled));
        assert_eq!(admission(false, true), Ok(()));
        assert_eq!(
            serde_json::to_string(&MailErrorV1::Private).unwrap(),
            r#""private""#
        );
    }

    #[cfg(feature = "work-product")]
    fn ask_refs(count: usize) -> Vec<(String, String, u32)> {
        (0..count)
            .map(|uid| ("m01".to_owned(), "INBOX".to_owned(), uid as u32 + 1))
            .collect()
    }

    #[cfg(feature = "work-product")]
    #[tokio::test]
    async fn ask_text_passes_the_same_admission_as_every_mail_command() {
        use zephium_mail::ask_text::AskScope;
        // Private and Disabled are answered before any read, exactly as
        // `admission` answers them for `gate`.
        for (private, on) in [(true, true), (true, false), (false, false)] {
            let refused = ask::ask_text_with(private, on, AskScope::Message, &ask_refs(1)).await;
            assert_eq!(refused, Err(admission(private, on).unwrap_err()));
        }
        assert_eq!(
            ask::ask_text_with(true, true, AskScope::Thread, &ask_refs(3)).await,
            Err(MailErrorV1::Private)
        );
        assert_eq!(
            ask::ask_text_with(false, false, AskScope::Selection, &ask_refs(3)).await,
            Err(MailErrorV1::Disabled)
        );
    }

    #[cfg(feature = "work-product")]
    #[tokio::test]
    async fn ask_text_refuses_bad_references_before_reading() {
        use zephium_mail::ask_text::AskScope;
        let refused = |refs: Vec<(String, String, u32)>, scope| async move {
            ask::ask_text_with(false, true, scope, &refs).await
        };
        assert_eq!(
            refused(ask_refs(ask::MAX_ASK_REFS + 1), AskScope::Selection).await,
            Err(MailErrorV1::InvalidInput)
        );
        assert_eq!(
            refused(Vec::new(), AskScope::Thread).await,
            Err(MailErrorV1::InvalidInput)
        );
        assert_eq!(
            refused(ask_refs(2), AskScope::Message).await,
            Err(MailErrorV1::InvalidInput)
        );
        for (account, folder) in [
            ("bad id", "INBOX"),
            ("", "INBOX"),
            ("m01", ""),
            ("m01", "IN\nBOX"),
        ] {
            assert_eq!(
                refused(
                    vec![(account.to_owned(), folder.to_owned(), 1)],
                    AskScope::Message
                )
                .await,
                Err(MailErrorV1::InvalidInput),
                "{account:?} {folder:?}"
            );
        }
        let long = "f".repeat(257);
        assert_eq!(
            refused(vec![("m01".to_owned(), long, 1)], AskScope::Message).await,
            Err(MailErrorV1::InvalidInput)
        );
        assert!(ask::ask_refs_ok(
            AskScope::Selection,
            &ask_refs(ask::MAX_ASK_REFS)
        ));
        // A well-formed id of an account that is not stored is refused too.
        assert!(refused(ask_refs(1), AskScope::Message).await.is_err());
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn ask_headers_carry_only_sender_subject_and_date() {
        let header = MessageHeader {
            uid: 1,
            message_id: Some("m1@example.com".into()),
            subject: "Invoice".into(),
            from: vec![Address {
                name: Some("Ann".into()),
                email: "ann@example.com".into(),
            }],
            to: vec![Address {
                name: None,
                email: "to@example.com".into(),
            }],
            cc: vec![Address {
                name: None,
                email: "cc@example.com".into(),
            }],
            date: Some(1_700_000_000),
            flags: Default::default(),
            size: 1,
            has_attachments: true,
            snippet: "secret snippet".into(),
            in_reply_to: None,
            references: Vec::new(),
        };
        let message = ask::ask_header(&header);
        assert_eq!(message.from, "Ann <ann@example.com>");
        assert_eq!(message.subject, "Invoice");
        assert_eq!(message.date, "2023-11-14 22:13 UTC");
        assert!(message.text.is_none() && message.html.is_none());
        let text =
            zephium_mail::ask_text::build(zephium_mail::ask_text::AskScope::Selection, &[message]);
        for hidden in ["to@example.com", "cc@example.com", "secret snippet"] {
            assert!(!text.contains(hidden), "{hidden}");
        }
    }

    #[test]
    fn account_records_validate_on_the_way_out_and_refuse_plain_text() {
        let account = Account {
            id: "m00".into(),
            display_name: "Ann".into(),
            email: "ann@example.com".into(),
            imap: Endpoint {
                host: "imap.example.com".into(),
                port: 993,
                security: Security::Tls,
            },
            smtp: Endpoint {
                host: "smtp.example.com".into(),
                port: 587,
                security: Security::StartTls,
            },
            username: "ann".into(),
            colour: "#336699".into(),
            signature: String::new(),
            save_sent_copy: true,
            auth: AuthKind::Password,
        };
        let record = account_record(&account);
        assert_eq!(account_from_record(record.clone()), Some(account.clone()));
        let oauth_kind = AuthKind::Oauth {
            provider: zephium_oauth::provider::Provider::Google,
            client_id: "123-abc.apps.googleusercontent.com".into(),
            tenant: None,
        };
        let signed_in =
            account_from_record_with(record.clone(), oauth_kind.clone()).expect("oauth");
        assert_eq!(signed_in.auth, oauth_kind);
        let out = serde_json::to_string(&account_out(&signed_in)).expect("json");
        assert!(out.contains("\"oauth\""));
        assert!(!out.contains("token"));
        let plain_out = serde_json::to_string(&account_out(&account)).expect("json");
        assert!(plain_out.contains("\"oauth\":null"));
        let mut plain = record.clone();
        plain.imap_security = "plain".into();
        assert!(account_from_record(plain).is_none());
        let mut hostile = record;
        hostile.imap_host = "evil host".into();
        assert!(account_from_record(hostile).is_none());
    }

    #[test]
    fn a_new_sign_in_fits_only_the_same_provider_and_address() {
        use zephium_oauth::provider::Provider;
        let mut account = Account {
            id: "m01".into(),
            display_name: "Ann".into(),
            email: "Ann@Example.com".into(),
            imap: Endpoint {
                host: "imap.gmail.com".into(),
                port: 993,
                security: Security::Tls,
            },
            smtp: Endpoint {
                host: "smtp.gmail.com".into(),
                port: 465,
                security: Security::Tls,
            },
            username: "Ann@Example.com".into(),
            colour: "#336699".into(),
            signature: String::new(),
            save_sent_copy: true,
            auth: AuthKind::Oauth {
                provider: Provider::Google,
                client_id: "123-abc.apps.googleusercontent.com".into(),
                tenant: None,
            },
        };
        assert!(regrant_fits(
            &account,
            Provider::Google,
            Some("ann@example.com")
        ));
        assert!(regrant_fits(
            &account,
            Provider::Google,
            Some(" ANN@EXAMPLE.COM ")
        ));
        // No address named: the provider decides, as when the account was added.
        assert!(regrant_fits(&account, Provider::Google, None));
        // Someone else's account, or the other provider, is refused.
        assert!(!regrant_fits(
            &account,
            Provider::Google,
            Some("bob@example.com")
        ));
        assert!(!regrant_fits(
            &account,
            Provider::Microsoft,
            Some("ann@example.com")
        ));
        assert!(!regrant_fits(&account, Provider::Microsoft, None));
        // A password account takes no grant at all.
        account.auth = AuthKind::Password;
        assert!(!regrant_fits(
            &account,
            Provider::Google,
            Some("ann@example.com")
        ));
    }

    #[test]
    fn the_dto_carries_no_password_and_errors_carry_no_text() {
        let account = Account {
            id: "m00".into(),
            display_name: "Ann".into(),
            email: "ann@example.com".into(),
            imap: Endpoint {
                host: "h.example.com".into(),
                port: 993,
                security: Security::Tls,
            },
            smtp: Endpoint {
                host: "h.example.com".into(),
                port: 465,
                security: Security::Tls,
            },
            username: "ann".into(),
            colour: "#000000".into(),
            signature: String::new(),
            save_sent_copy: false,
            auth: AuthKind::Password,
        };
        let json = serde_json::to_string(&account_out(&account)).expect("json");
        assert!(!json.contains("password"));
        assert_eq!(
            serde_json::to_string(&MailErrorV1::from(MailError::AuthFailed)).expect("json"),
            "\"auth_failed\""
        );
    }

    #[test]
    fn drafts_are_decoded_and_bounded() {
        use base64::Engine as _;
        let draft = |data: String| MailDraftV1 {
            to: vec![MailAddressV1 {
                name: None,
                email: " bob@example.com ".into(),
            }],
            cc: Vec::new(),
            bcc: Vec::new(),
            subject: "s".into(),
            text: "t".into(),
            html: None,
            attachments: vec![MailOutgoingAttachmentV1 {
                filename: "a.txt".into(),
                content_type: "text/plain".into(),
                data_base64: data,
            }],
            in_reply_to: None,
            references: Vec::new(),
            calendar: None,
            protection: None,
        };
        let ok = draft_in(&draft(
            base64::engine::general_purpose::STANDARD.encode(b"hi"),
        ))
        .expect("draft");
        assert_eq!(ok.attachments[0].data, b"hi");
        assert_eq!(ok.to[0].email, "bob@example.com");
        assert_eq!(
            draft_in(&draft("***".into())),
            Err(MailErrorV1::InvalidInput)
        );
        assert_eq!(
            draft_in(&draft("A".repeat(MAX_DRAFT_BYTES + 1))),
            Err(MailErrorV1::TooLarge)
        );
    }

    #[test]
    fn account_ids_are_valid_and_unique() {
        let first = new_account_id().expect("id");
        let second = new_account_id().expect("id");
        assert!(mail::id_ok(&first));
        assert_ne!(first, second);
    }

    #[test]
    fn accounts_follow_the_saved_order_and_the_rest_keep_their_place() {
        let ids = |items: Vec<&str>| items.into_iter().map(str::to_owned).collect::<Vec<_>>();
        let order = ids(vec!["c", "gone", "a"]);
        let sorted = apply_order(ids(vec!["a", "b", "c", "d"]), &order, |id| id.as_str());
        assert_eq!(sorted, ids(vec!["c", "a", "b", "d"]));
        let untouched = apply_order(ids(vec!["a", "b"]), &[], |id| id.as_str());
        assert_eq!(untouched, ids(vec!["a", "b"]));
    }

    #[test]
    fn a_removed_account_leaves_the_auto_send_list_and_the_rest_stay() {
        let some = |list: &str| Some(list.to_owned());
        assert_eq!(
            auto_send_list_without("acc-1\nacc-2", "acc-1"),
            some("acc-2")
        );
        assert_eq!(
            auto_send_list_without("acc-2\nacc-1", "acc-1"),
            some("acc-2")
        );
        assert_eq!(auto_send_list_without("acc-1", "acc-1"), some(""));
        // An id that only starts like the removed one stays.
        assert_eq!(
            auto_send_list_without("acc-10\nacc-1", "acc-1"),
            some("acc-10")
        );
        // Not listed: nothing to store.
        assert_eq!(auto_send_list_without("acc-2", "acc-1"), None);
        assert_eq!(auto_send_list_without("", "acc-1"), None);
        // A list the rules refuse names no account, so it is left alone.
        assert_eq!(auto_send_list_without("acc-1\nacc-1", "acc-1"), None);
        assert_eq!(auto_send_list_without("bad\u{7}id\nacc-1", "acc-1"), None);
    }

    #[test]
    fn a_saved_order_is_validated_bounded_and_deduplicated() {
        let ids = |items: &[&str]| items.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            clean_order(ids(&["m1", "m2", "m1"])).expect("order"),
            ids(&["m1", "m2"])
        );
        assert_eq!(
            clean_order(Vec::new()).expect("empty"),
            Vec::<String>::new()
        );
        assert_eq!(clean_order(ids(&["bad id"])), Err(MailError::InvalidInput));
        assert_eq!(clean_order(ids(&[""])), Err(MailError::InvalidInput));
        assert_eq!(clean_order(ids(&["../x"])), Err(MailError::InvalidInput));
        let many = (0..=MAX_ACCOUNTS).map(|n| format!("m{n}")).collect();
        assert_eq!(clean_order(many), Err(MailError::InvalidInput));
    }

    #[test]
    fn the_autoconfig_client_refuses_private_targets_and_redirects_to_them() {
        let fetcher = HttpsFetcher::new();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        for url in [
            "http://autoconfig.example.com/config.xml",
            "https://127.0.0.1/config.xml",
            "https://[::1]/config.xml",
            "https://169.254.169.254/latest/meta-data",
            "https://192.168.1.1/config.xml",
            "https://localhost/config.xml",
            "https://router.local/config.xml",
        ] {
            let result = runtime.block_on(fetcher.fetch(url));
            assert_eq!(result, Err(MailError::InvalidInput), "{url}");
        }
        // Redirect hops obey the same URL policy as the first request.
        let hop = |next: &str| {
            remote_images::redirect_allowed(0, &reqwest::Url::parse(next).expect("url"))
        };
        assert!(hop("https://autoconfig.provider.example/v1.1/example.com"));
        for next in [
            "https://10.0.0.5/x",
            "https://127.0.0.1/x",
            "https://169.254.169.254/x",
            "https://[fe80::1]/x",
            "https://intranet/x",
            "http://autoconfig.provider.example/x",
        ] {
            assert!(!hop(next), "{next}");
        }
    }

    #[test]
    fn the_image_client_builds_and_refuses_unsafe_urls_before_any_request() {
        let fetcher = ReqwestImages::new();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        for url in [
            "http://example.com/a.png",
            "https://127.0.0.1/a.png",
            "https://localhost/a.png",
        ] {
            let parsed = reqwest::Url::parse(url).expect("url");
            let result = runtime.block_on(fetcher.fetch(&parsed, 1024));
            assert_eq!(result, Err(MailError::InvalidInput), "{url}");
        }
    }

    #[test]
    fn a_checked_target_goes_to_the_proxy_by_name() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 1024];
                let n = stream.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
            }
        });
        let client = PublicHttps::with(
            |_| Ok(vec![std::net::SocketAddr::from(([93, 184, 216, 34], 0))]),
            format!("http://{addr}"),
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let result = runtime.block_on(client.get("https://images.example.com/a.png", None));
        assert!(result.is_err());
        let received = rx.recv_timeout(Duration::from_secs(5)).expect("connect");
        assert!(
            received.starts_with("CONNECT images.example.com:443 "),
            "{received:?}"
        );
    }

    #[test]
    fn a_target_with_a_private_address_never_reaches_the_proxy() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        listener.set_nonblocking(true).expect("nonblocking");
        let client = PublicHttps::with(
            |_| Ok(vec![std::net::SocketAddr::from(([10, 0, 0, 7], 0))]),
            format!("http://{addr}"),
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let result = runtime.block_on(client.get("https://images.example.com/a.png", None));
        assert_eq!(result.unwrap_err(), MailError::InvalidInput);
        let err = listener.accept().unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock);
    }

    #[test]
    fn writing_an_attachment_replaces_atomically() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("a.bin");
        std::fs::write(&path, b"old").expect("seed");
        write_attachment(&path, b"new").expect("write");
        assert_eq!(std::fs::read(&path).expect("read"), b"new");
        assert_eq!(std::fs::read_dir(dir.path()).expect("list").count(), 1);
    }

    #[test]
    fn rules_cross_the_boundary_both_ways_and_are_validated_before_storing() {
        let wire = MailRuleV1 {
            field: MailRuleFieldV1::Subject,
            contains: "  invoice ".into(),
            action: MailRuleActionV1::Move,
            folder: Some("Bills".into()),
            enabled: Some(false),
        };
        let rule = rule_in(&wire);
        assert!(!rule.enabled, "the switch crosses the boundary");
        assert_eq!(rule.contains, "invoice", "the text is trimmed");
        assert_eq!(
            rule_out(&rule),
            MailRuleV1 {
                contains: "invoice".into(),
                ..wire
            }
        );
        // Refusals happen before the store is touched (there is none in a unit test).
        let bad = [
            Rule {
                contains: String::new(),
                ..rule.clone()
            },
            Rule {
                folder: None,
                ..rule.clone()
            },
            Rule {
                contains: "a
Bcc: x"
                    .into(),
                ..rule.clone()
            },
        ];
        for bad in bad {
            assert_eq!(
                store_rules("acc-1", vec![bad]),
                Err(MailError::InvalidInput)
            );
        }
        let many = vec![rule; rules::MAX_RULES_PER_ACCOUNT + 1];
        assert_eq!(store_rules("acc-1", many), Err(MailError::TooLarge));
    }

    #[test]
    fn only_a_clicked_mailto_link_is_taken_over() {
        use zephium_core::ports::engine::EngineEvent;
        let event = |url: &str, user_gesture: bool| EngineEvent::ExternalAppRequested {
            id: zephium_core::ids::ItemId::generate(),
            url: url.into(),
            app: None,
            user_gesture,
            initiator: zephium_core::navigation::AppLinkSource::Page,
        };
        assert!(is_mailto_request(&event("mailto:a@example.com", true)));
        assert!(is_mailto_request(&event(
            "MAILTO:a@example.com?subject=x",
            true
        )));
        assert!(!is_mailto_request(&event("mailto:a@example.com", false)));
        assert!(!is_mailto_request(&event("zoommtg://zoom.us/join", true)));
        assert!(!is_mailto_request(&EngineEvent::RuntimeRestartRequired));
    }

    #[test]
    fn a_typed_mailto_link_becomes_the_clicked_link_request() {
        assert_eq!(
            typed_mailto("  mailto:a@example.com?subject=Hi%20there  "),
            Some("mailto:a@example.com?subject=Hi%20there")
        );
        assert_eq!(
            typed_mailto("MAILTO:a@example.com"),
            Some("MAILTO:a@example.com")
        );
        for other in [
            "",
            "example.com",
            "mailto",
            "mail to:a@example.com",
            "https://example.com/?u=mailto:a@example.com",
            "zoommtg://zoom.us/join",
        ] {
            assert_eq!(typed_mailto(other), None, "{other}");
        }

        let tab = zephium_core::ids::ItemId::generate();
        let link = "mailto:a@example.com?cc=b@example.com&subject=Hi%20there&body=Yo";
        let event = typed_mailto_event(tab, link);
        assert!(is_mailto_request(&event));
        let zephium_core::ports::engine::EngineEvent::ExternalAppRequested { id, url, .. } = event
        else {
            panic!("a typed link is an external-app request");
        };
        assert_eq!(id, tab);
        let wire = mailto_out(zephium_mail::mailto::parse(&url).unwrap());
        assert_eq!(wire.to, ["a@example.com"]);
        assert_eq!(wire.cc, ["b@example.com"]);
        assert_eq!(wire.subject, "Hi there");
        assert_eq!(wire.body, "Yo");
    }

    #[test]
    fn a_malformed_typed_mailto_link_is_refused_by_the_parser() {
        for bad in [
            "mailto:not-an-address",
            "mailto:a@example.com?subject=Hi%0D%0ABcc:x@example.com",
            "mailto:a@example.com?subject=%ZZ",
            "mailto:a@example.com,<b@example.com>",
        ] {
            let link = typed_mailto(bad).expect("typed as a mailto link");
            assert!(zephium_mail::mailto::parse(link).is_err(), "{bad}");
        }
        let long = format!("mailto:a@example.com?body={}", "a".repeat(20_000));
        assert!(zephium_mail::mailto::parse(&long).is_err());
    }

    #[test]
    fn a_parsed_link_carries_only_the_compose_fields() {
        let wire = mailto_out(
            zephium_mail::mailto::parse("mailto:a@example.com?cc=b@example.com&subject=Hi&body=Yo")
                .expect("parse"),
        );
        assert_eq!(wire.to, ["a@example.com"]);
        assert_eq!(wire.cc, ["b@example.com"]);
        assert!(wire.bcc.is_empty());
        assert_eq!((wire.subject.as_str(), wire.body.as_str()), ("Hi", "Yo"));
    }

    #[test]
    fn a_body_lists_its_calendar_parts_and_a_draft_carries_only_a_reply_alternative() {
        let mut body = MessageBody {
            header: header(),
            ..MessageBody::default()
        };
        body.attachments = vec![
            AttachmentInfo {
                part: 0,
                filename: "a.pdf".into(),
                content_type: "application/pdf".into(),
                size: 3,
                content_id: None,
                inline: false,
                method: None,
            },
            AttachmentInfo {
                part: 1,
                filename: "invite.ics".into(),
                content_type: "text/calendar".into(),
                size: 90,
                content_id: None,
                inline: false,
                method: Some("REQUEST".into()),
            },
        ];
        let wire = body_out(&body);
        assert_eq!(
            wire.invitations,
            vec![MailInvitationPartV1 {
                part: 1,
                method: Some("REQUEST".into()),
                filename: "invite.ics".into(),
                size: 90,
            }]
        );
        let draft = MailDraftV1 {
            to: vec![],
            cc: vec![],
            bcc: vec![],
            subject: "Accepted: Plan".into(),
            text: "ok".into(),
            html: None,
            attachments: vec![],
            in_reply_to: None,
            references: vec![],
            calendar: Some(MailCalendarBodyV1 {
                method: "REPLY".into(),
                ics: "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n".into(),
            }),
            protection: None,
        };
        let converted = draft_in(&draft).expect("converts");
        assert_eq!(
            converted.calendar.as_ref().map(|c| c.method.as_str()),
            Some("REPLY")
        );
    }

    #[test]
    fn aliases_are_validated_before_storing() {
        let account = Account {
            id: "m00".into(),
            display_name: "Ann".into(),
            email: "ann@example.com".into(),
            imap: Endpoint {
                host: "imap.example.com".into(),
                port: 993,
                security: Security::Tls,
            },
            smtp: Endpoint {
                host: "smtp.example.com".into(),
                port: 587,
                security: Security::StartTls,
            },
            username: "ann".into(),
            colour: "#336699".into(),
            signature: String::new(),
            save_sent_copy: true,
            auth: AuthKind::Password,
        };
        assert_eq!(
            store_aliases(&account, &["bad".into()]),
            Err(MailError::InvalidInput)
        );
        let eleven: Vec<String> = (0..11).map(|i| format!("a{i}@example.com")).collect();
        assert_eq!(store_aliases(&account, &eleven), Err(MailError::TooLarge));
        assert_eq!(
            store_aliases(&account, &["team@example.com".into()]),
            Err(MailError::Busy)
        );
        let json = r##"{
            "id": "m00",
            "display_name": "Ann",
            "email": "ann@example.com",
            "imap": {"host": "imap.example.com", "port": 993, "security": "tls"},
            "smtp": {"host": "smtp.example.com", "port": 587, "security": "start_tls"},
            "username": "ann",
            "colour": "#336699",
            "signature": "",
            "save_sent_copy": true,
            "password": null
        }"##;
        let update: MailAccountUpdateV1 = serde_json::from_str(json).expect("update");
        assert!(update.aliases.is_none());
    }

    #[test]
    fn sign_in_failed_round_trips_and_blocks_watcher_on_restart() {
        let mut failed = std::collections::HashSet::new();
        failed.insert("acc-1".to_owned());
        let json = serialize_sign_in_failed(&failed).expect("json");
        let restored = parse_sign_in_failed(&json);
        assert!(restored.contains("acc-1"));
        assert!(parse_sign_in_failed(r#"["../bad","acc-2"]"#) == ["acc-2".to_owned()].into());

        let running = std::collections::HashSet::new();
        let accounts = vec!["acc-1".to_owned(), "acc-2".to_owned()];
        let (start, stop) = watcher_plan(true, &running, &accounts, &restored);
        assert_eq!(start, vec!["acc-2".to_owned()]);
        assert!(stop.is_empty());
    }

    #[test]
    fn search_failed_line_holds_only_closed_words() {
        for error in [
            MailError::InvalidInput,
            MailError::NotFound,
            MailError::Offline,
            MailError::Timeout,
            MailError::Tls,
            MailError::AuthFailed,
            MailError::ServerRejected,
            MailError::Protocol,
            MailError::TooLarge,
            MailError::AddressRejected,
            MailError::NoTrash,
            MailError::Credentials,
            MailError::Unsupported,
            MailError::Busy,
            MailError::Internal,
            MailError::MissingKey,
            MailError::CryptoUnavailable,
            MailError::CryptoFailed,
            MailError::AlreadyAdded,
        ] {
            let line = search_failed_line(account_kind(&AuthKind::Password), error);
            let cause = line
                .strip_prefix("mail: search_failed kind=imap cause=")
                .expect("fixed prefix");
            assert!(!cause.is_empty());
            assert!(cause.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'));
        }
        assert_eq!(
            search_failed_line("unknown", MailError::NotFound),
            "mail: search_failed kind=unknown cause=not_found"
        );
    }

    #[test]
    fn diagnostic_line_formats_duration_and_sanitises_command_name() {
        assert_eq!(
            diagnostic_line("messages", true, 42),
            "mail: command=messages ok=true ms=42"
        );
        assert_eq!(
            diagnostic_line("search", false, 0),
            "mail: command=search ok=false ms=0"
        );
        assert_eq!(
            diagnostic_line("bad\ncommand", true, 7),
            "mail: command=unknown ok=true ms=7"
        );
        assert_eq!(
            diagnostic_line("", false, 1),
            "mail: command=unknown ok=false ms=1"
        );
        assert_eq!(
            phase_diagnostic_line(
                "gmail",
                zephium_mail::imap::Timings {
                    connect_ms: 12,
                    select_ms: 34,
                    fetch_ms: 56,
                    reused: true,
                    new_rows: 2,
                    known_rows: 48,
                    bytes: 4096,
                }
            ),
            "mail: phase connect=12ms select=34ms fetch=56ms reused=true new=2 known=48 bytes=4096 kind=gmail"
        );
        let fill = zephium_mail::engine::PreviewFill {
            rows: 10,
            with_text: 9,
            bytes: 2048,
            failed: Some(MailError::Timeout),
        };
        assert_eq!(
            previews_line("imap", 50, fill, 800),
            "mail: previews ok=false asked=50 rows=10 text=9 bytes=2048 ms=800 kind=imap"
        );
    }

    #[test]
    fn saved_rows_take_the_previews_known_in_memory() {
        let row = |uid: u32| {
            message_record(&MessageHeader {
                uid,
                ..MessageHeader::default()
            })
            .unwrap()
        };
        let known = HashMap::from([(2, "Hello".to_owned())]);
        let rows = with_known_snippets(vec![row(3), row(2)], &known);
        assert_eq!(rows[0].snippet, "");
        assert_eq!(rows[1].snippet, "Hello");
    }

    #[test]
    fn a_preview_read_asking_the_same_uids_again_is_a_repeat() {
        use std::time::Instant;
        let t0 = Instant::now();
        let inbox = ("acc".to_owned(), "INBOX".to_owned());
        let sent = ("acc".to_owned(), "Sent".to_owned());
        let asked = [1, 2, 3];
        let mut last = LastFills::new();
        // First time: nothing remembered, so nothing is a repeat.
        assert!(!previews_repeat(&last, &inbox, &asked, t0));
        remember_fill(&mut last, inbox.clone(), asked.to_vec(), t0);
        // Same again, within the window.
        assert!(previews_repeat(&last, &inbox, &asked, t0));
        assert!(previews_repeat(
            &last,
            &inbox,
            &asked,
            t0 + Duration::from_secs(59)
        ));
        // One UID more.
        assert!(!previews_repeat(
            &last,
            &inbox,
            &[1, 2, 3, 4],
            t0 + Duration::from_secs(1)
        ));
        // After 60 seconds.
        assert!(!previews_repeat(
            &last,
            &inbox,
            &asked,
            t0 + Duration::from_secs(60)
        ));
        // Another folder of the same account.
        assert!(!previews_repeat(
            &last,
            &sent,
            &asked,
            t0 + Duration::from_secs(1)
        ));
    }

    #[test]
    fn the_last_fills_keep_32_folders_and_drop_the_oldest() {
        use std::time::Instant;
        let t0 = Instant::now();
        let key = |n: usize| ("acc".to_owned(), format!("folder {n}"));
        let mut last = LastFills::new();
        for n in 0..=LAST_FILLS_MAX {
            let at = t0 + Duration::from_secs(n as u64);
            remember_fill(&mut last, key(n), vec![1], at);
        }
        assert_eq!(last.len(), LAST_FILLS_MAX);
        assert!(!last.contains_key(&key(0)), "the oldest folder goes");
        assert!(last.contains_key(&key(1)));
        assert!(last.contains_key(&key(LAST_FILLS_MAX)));
        // A folder already known is updated in place, nothing else goes.
        remember_fill(&mut last, key(5), vec![1, 2], t0 + Duration::from_secs(100));
        assert_eq!(last.len(), LAST_FILLS_MAX);
        assert!(last.contains_key(&key(1)));
        assert_eq!(last[&key(5)].0, vec![1, 2]);
    }

    #[test]
    fn a_repeated_preview_read_logs_only_the_count() {
        assert_eq!(previews_repeated_line(3), "mail: previews repeated asked=3");
    }

    #[test]
    fn folder_commands_refuse_private_disabled_and_bad_input() {
        // Every folder command passes `gate` first, so these come before any
        // input check, account load or server command.
        assert_eq!(admission(true, true), Err(MailErrorV1::Private));
        assert_eq!(admission(true, false), Err(MailErrorV1::Private));
        assert_eq!(admission(false, false), Err(MailErrorV1::Disabled));
        assert_eq!(admission(false, true), Ok(()));

        let long_name = "x".repeat(zephium_mail::engine::MAX_FOLDER_LEAF_CHARS + 1);
        for bad in [
            "",
            "   ",
            "a\u{7}b",
            "line\nbreak",
            "tab\there",
            long_name.as_str(),
        ] {
            assert_eq!(
                folder_name_input(bad).map_err(MailErrorV1::from),
                Err(MailErrorV1::InvalidInput),
                "name {bad:?}"
            );
        }
        let longest = "x".repeat(zephium_mail::engine::MAX_FOLDER_LEAF_CHARS);
        for good in [
            " Receipts ",
            "Rechnungen für 2024",
            "Проекты",
            longest.as_str(),
        ] {
            assert!(folder_name_input(good).is_ok(), "name {good:?}");
        }

        let long_path = "p".repeat(zephium_mail::limits::MAX_FOLDER_NAME_BYTES + 1);
        for bad in ["", "a\rb", "INBOX\u{0}", long_path.as_str()] {
            assert_eq!(
                folder_path_input(bad).map_err(MailErrorV1::from),
                Err(MailErrorV1::InvalidInput),
                "path {bad:?}"
            );
        }
        for good in ["INBOX", "Projects/Alpha", "[Gmail]/All Mail", "Entwürfe"] {
            assert!(folder_path_input(good).is_ok(), "path {good:?}");
        }

        // The engine's refusals (a delimiter inside the name, a protected
        // folder, a server NO) reach the frame as closed codes only.
        assert_eq!(
            MailErrorV1::from(MailError::InvalidInput),
            MailErrorV1::InvalidInput
        );
        assert_eq!(
            MailErrorV1::from(MailError::ServerRejected),
            MailErrorV1::ServerRejected
        );
        assert_eq!(
            serde_json::to_string(&MailDeleteImpactV1 {
                messages: 3,
                subfolders: 1
            })
            .unwrap(),
            r#"{"messages":3,"subfolders":1}"#
        );
    }

    #[test]
    fn message_folder_commands_refuse_private_disabled_and_bad_input() {
        // mail_mark_folder_read, mail_empty_folder, mail_copy and mail_source
        // pass `gate` first, then check every folder path they get.
        assert_eq!(admission(true, true), Err(MailErrorV1::Private));
        assert_eq!(admission(false, false), Err(MailErrorV1::Disabled));
        for bad in ["", "Trash\r\n", "a\u{1b}b"] {
            assert_eq!(
                folder_path_input(bad).map_err(MailErrorV1::from),
                Err(MailErrorV1::InvalidInput)
            );
        }
        // A non Trash/Junk folder, a changed count, a bad UID: the engine's
        // refusal reaches the frame as the closed code.
        assert_eq!(
            MailErrorV1::from(MailError::InvalidInput),
            MailErrorV1::InvalidInput
        );
        assert_eq!(
            MailErrorV1::from(MailError::NotFound),
            MailErrorV1::NotFound
        );
        assert_eq!(
            serde_json::to_string(&MailSourceV1 {
                text: "Subject: x\r\n".into(),
                truncated: true
            })
            .unwrap(),
            r#"{"text":"Subject: x\r\n","truncated":true}"#
        );
    }

    #[test]
    fn cached_messages_validates_folder_and_returns_empty_from_cache_page() {
        assert!(cached_folder_ok("INBOX"));
        assert!(!cached_folder_ok(""));
        assert!(!cached_folder_ok("INBOX\r\n"));
        let empty = cached_page_from_rows(&[], 50);
        assert!(empty.from_cache);
        assert!(empty.messages.is_empty());
        assert_eq!(empty.total, 0);
        assert_eq!(empty.next_before, None);
        assert_eq!(admission(true, true), Err(MailErrorV1::Private));
        assert_eq!(admission(false, false), Err(MailErrorV1::Disabled));
    }

    #[test]
    fn save_all_names_never_collide() {
        let mut taken = std::collections::HashSet::new();
        assert_eq!(taken_free_name("report.pdf", &mut taken), "report.pdf");
        assert_eq!(taken_free_name("Report.PDF", &mut taken), "Report (2).PDF");
        assert_eq!(taken_free_name("report.pdf", &mut taken), "report (3).pdf");
        assert_eq!(taken_free_name("notes", &mut taken), "notes");
        assert_eq!(taken_free_name("notes", &mut taken), "notes (2)");
        assert_eq!(numbered(".hidden", 2), ".hidden (2)");
    }

    #[test]
    fn save_all_skips_files_already_there() {
        let dir = tempfile::tempdir().unwrap();
        let first = free_path(dir.path(), "a.txt").unwrap();
        write_new_attachment(&first, b"one").unwrap();
        let second = free_path(dir.path(), "a.txt").unwrap();
        assert_eq!(second.file_name().unwrap(), "a (2).txt");
        write_new_attachment(&second, b"two").unwrap();
        assert!(write_new_attachment(&first, b"again").is_err());
        assert_eq!(std::fs::read(&first).unwrap(), b"one");
    }

    #[test]
    fn previews_only_known_image_and_pdf_bytes() {
        assert_eq!(preview_kind(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(preview_kind(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(preview_kind(b"GIF89a.."), Some("image/gif"));
        assert_eq!(preview_kind(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(preview_kind(b"%PDF-1.7\n"), Some("application/pdf"));
        assert_eq!(
            preview_kind(b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            None
        );
        assert_eq!(preview_kind(b"<html><script>"), None);
        assert_eq!(preview_kind(b"RIFF"), None);
        assert_eq!(preview_kind(b""), None);
    }

    #[test]
    fn exported_message_names_are_clean_eml_files() {
        assert_eq!(eml_name("Quarterly report"), "Quarterly report.eml");
        assert_eq!(eml_name("Re: a/b\\c?"), "Re_ a_b_c_.eml");
        assert_eq!(eml_name(""), "message.eml");
        assert_eq!(eml_name("   "), "message.eml");
        assert_eq!(eml_name("CON"), "_CON.eml");
        assert_eq!(eml_name("saved.EML"), "saved.EML");
        assert!(eml_name(&"x".repeat(500)).len() <= 84);
    }

    #[test]
    fn signature_formats_default_to_plain_and_read_snake_case() {
        let format: MailSignatureFormatV1 = serde_json::from_str("\"html\"").unwrap();
        assert_eq!(format, MailSignatureFormatV1::Html);
        assert_eq!(
            MailSignatureFormatV1::default(),
            MailSignatureFormatV1::Plain
        );
        assert!(serde_json::from_str::<MailSignatureFormatV1>("\"rtf\"").is_err());
        let map: HashMap<String, MailSignatureFormatV1> =
            serde_json::from_str(r#"{"acc-1":"markdown"}"#).unwrap();
        assert_eq!(map["acc-1"], MailSignatureFormatV1::Markdown);
    }
}

#[cfg(test)]
mod open_tests {
    use super::*;
    use zephium_ipc::page_assist::PAGE_ASSIST_MAX_MAIL_ID_BYTES;

    fn reference(account: &str, folder: &str, uid: u32) -> MailRefV1 {
        MailRefV1 {
            account: account.to_owned(),
            folder: folder.to_owned(),
            uid,
        }
    }

    fn open(account: &str, folder: &str, uid: u32) -> Option<OpenRef> {
        Some((account.to_owned(), folder.to_owned(), uid))
    }

    fn kept(slot: &Mutex<Option<OpenRef>>) -> Option<OpenRef> {
        slot.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    #[test]
    fn the_open_email_is_set_replaced_and_cleared() {
        let slot = Mutex::new(None);
        set_open(&slot, Some(&reference("m01", "INBOX", 7))).unwrap();
        assert_eq!(kept(&slot), open("m01", "INBOX", 7));
        set_open(&slot, Some(&reference("m01", "Work/Clients", 9))).unwrap();
        assert_eq!(kept(&slot), open("m01", "Work/Clients", 9));
        set_open(&slot, None).unwrap();
        assert_eq!(kept(&slot), None);
    }

    #[test]
    fn a_bad_reference_is_refused_and_the_one_kept_stays() {
        let slot = Mutex::new(None);
        set_open(&slot, Some(&reference("m01", "INBOX", 7))).unwrap();
        let long_folder = "f".repeat(PAGE_ASSIST_MAX_MAIL_ID_BYTES + 1);
        let refused = [
            reference("", "INBOX", 7),
            reference("m 01/../x", "INBOX", 7),
            reference(&"a".repeat(41), "INBOX", 7),
            reference("m01", "", 7),
            reference("m01", "IN\nBOX", 7),
            reference("m01", &long_folder, 7),
            reference("m01", "INBOX", 0),
        ];
        for bad in &refused {
            assert_eq!(
                set_open(&slot, Some(bad)),
                Err(MailErrorV1::InvalidInput),
                "{bad:?}"
            );
        }
        assert_eq!(kept(&slot), open("m01", "INBOX", 7));
    }

    #[test]
    fn removing_the_account_forgets_only_its_open_email() {
        let slot = Mutex::new(None);
        set_open(&slot, Some(&reference("m01", "INBOX", 7))).unwrap();
        forget_open_in(&slot, "m02");
        assert_eq!(kept(&slot), open("m01", "INBOX", 7));
        forget_open_in(&slot, "m01");
        assert_eq!(kept(&slot), None);
    }

    #[test]
    fn mail_switched_off_clears_the_open_email() {
        let slot = Mutex::new(None);
        set_open(&slot, Some(&reference("m01", "INBOX", 7))).unwrap();
        clear_open(&slot);
        assert_eq!(kept(&slot), None);
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn the_ai_sees_the_open_email_only_when_mail_is_on_and_no_private_window() {
        let slot = Mutex::new(None);
        set_open(&slot, Some(&reference("m01", "INBOX", 7))).unwrap();
        assert_eq!(
            ask::open_if_admitted(&slot, false, true),
            open("m01", "INBOX", 7)
        );
        assert_eq!(ask::open_if_admitted(&slot, true, true), None);
        assert_eq!(ask::open_if_admitted(&slot, false, false), None);
        assert_eq!(ask::open_if_admitted(&slot, true, false), None);
        // A refusal keeps the reference: the window or the setting may come back.
        assert_eq!(kept(&slot), open("m01", "INBOX", 7));
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn the_ai_reads_nothing_when_no_email_is_set() {
        // Nothing sets the real slot in tests, so whatever the window and the
        // setting say, the AI gets no email.
        assert_eq!(ask::ask_open(), None);
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn ask_snippets_is_empty_when_private_or_mail_is_off() {
        let mut known = HashMap::new();
        known.insert(7, "First line of the message".to_owned());
        let read = |account: &str, folder: &str| {
            assert_eq!((account, folder), ("m01", "INBOX"));
            known.clone()
        };
        assert_eq!(
            ask::snippets_if_admitted(false, true, "m01", "INBOX", read),
            known
        );
        assert!(
            ask::snippets_if_admitted(true, true, "m01", "INBOX", |_, _| {
                panic!("must not read while private")
            })
            .is_empty()
        );
        assert!(
            ask::snippets_if_admitted(false, false, "m01", "INBOX", |_, _| {
                panic!("must not read while mail is off")
            })
            .is_empty()
        );
        assert!(
            ask::snippets_if_admitted(true, false, "m01", "INBOX", |_, _| {
                panic!("must not read while private and mail is off")
            })
            .is_empty()
        );
    }

    #[test]
    fn the_log_line_names_the_command_and_outcome_only() {
        assert_eq!(
            diagnostic_line("mail_open_set", true, 0),
            "mail: command=mail_open_set ok=true ms=0"
        );
    }
}
