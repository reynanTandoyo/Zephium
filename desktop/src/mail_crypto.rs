//! Fork (T-712): OpenPGP and S/MIME for Mail. A child module of `mail`, so
//! it uses the same gate (Mail on, not in a private window, in-flight
//! limit). Keys live in the person's GnuPG keyring; Zephium lists, imports,
//! exports and removes public keys there, and remembers which OpenPGP keys
//! the person accepted for encryption (app setting `mail.crypto.accepted`).
//! Decrypted mail is searchable only while `mail.crypto.search` is on.
//! Key files come only from the system file dialog; nothing here logs an
//! address, a fingerprint or message text.

use std::collections::HashSet;

use zephium_mail::crypto::gnupg::GnuPg;
use zephium_mail::crypto::{
    self as mail_crypto, Crypto, CryptoProblem, Key, KeyState, Protection, Protocol, Security,
    SignatureState, Validity,
};

use super::*;

/// JSON array of OpenPGP fingerprints the person accepted for encryption.
const SETTING_ACCEPTED: &str = "mail.crypto.accepted";
/// `1` while decrypted mail is indexed for local search.
pub(super) const SETTING_SEARCH: &str = "mail.crypto.search";
/// Most accepted fingerprints kept.
const MAX_ACCEPTED: usize = 500;
/// Longest pasted key text, in bytes.
const MAX_PASTED_KEY_BYTES: usize = 256 * 1024;

/// The one GnuPG of this app, found once (file checks only).
pub(super) fn backend() -> std::sync::Arc<GnuPg> {
    static BACKEND: OnceLock<std::sync::Arc<GnuPg>> = OnceLock::new();
    BACKEND
        .get_or_init(|| std::sync::Arc::new(GnuPg::discover()))
        .clone()
}

// ---------------------------------------------------------------------------
// Wire types
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) enum MailCryptoProtocolV1 {
    #[serde(rename = "openpgp")]
    OpenPgp,
    #[serde(rename = "smime")]
    Smime,
}

impl From<MailCryptoProtocolV1> for Protocol {
    fn from(protocol: MailCryptoProtocolV1) -> Self {
        match protocol {
            MailCryptoProtocolV1::OpenPgp => Self::OpenPgp,
            MailCryptoProtocolV1::Smime => Self::Smime,
        }
    }
}

impl From<Protocol> for MailCryptoProtocolV1 {
    fn from(protocol: Protocol) -> Self {
        match protocol {
            Protocol::OpenPgp => Self::OpenPgp,
            Protocol::Smime => Self::Smime,
        }
    }
}

/// Sign or encrypt an outgoing message.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailProtectionV1 {
    pub(crate) protocol: MailCryptoProtocolV1,
    pub(crate) sign: bool,
    pub(crate) encrypt: bool,
}

impl From<MailProtectionV1> for Protection {
    fn from(protection: MailProtectionV1) -> Self {
        Self {
            protocol: protection.protocol.into(),
            sign: protection.sign,
            encrypt: protection.encrypt,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailSignatureStateV1 {
    Good,
    Bad,
    Expired,
    ExpiredKey,
    Revoked,
    UnknownKey,
    Error,
}

/// A checked signature on a received message.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq)]
pub(crate) struct MailSignatureV1 {
    pub(crate) state: MailSignatureStateV1,
    pub(crate) fingerprint: Option<String>,
    /// The signer as their key names them; untrusted text.
    pub(crate) signer: Option<String>,
    pub(crate) signer_emails: Vec<String>,
    /// GnuPG trusts the key (web of trust, a trusted certificate chain, or
    /// the person's own key).
    pub(crate) trusted: bool,
    /// One of the signer's addresses is the From address.
    pub(crate) matches_sender: bool,
    /// When it was made, seconds since the epoch.
    pub(crate) created: Option<f64>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MailCryptoProblemV1 {
    NoTool,
    NoSecretKey,
    DecryptFailed,
    Malformed,
    Cancelled,
    Timeout,
    TooLarge,
    NotFound,
    Refused,
}

impl From<CryptoProblem> for MailCryptoProblemV1 {
    fn from(problem: CryptoProblem) -> Self {
        match problem {
            CryptoProblem::NoTool => Self::NoTool,
            CryptoProblem::NoSecretKey => Self::NoSecretKey,
            CryptoProblem::DecryptFailed => Self::DecryptFailed,
            CryptoProblem::Malformed => Self::Malformed,
            CryptoProblem::Cancelled => Self::Cancelled,
            CryptoProblem::Timeout => Self::Timeout,
            CryptoProblem::TooLarge => Self::TooLarge,
            CryptoProblem::NotFound => Self::NotFound,
            CryptoProblem::Refused => Self::Refused,
        }
    }
}

/// How a received message was protected.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq)]
pub(crate) struct MailMessageSecurityV1 {
    pub(crate) protocol: MailCryptoProtocolV1,
    /// It was encrypted, whether or not it opened.
    pub(crate) encrypted: bool,
    pub(crate) signature: Option<MailSignatureV1>,
    /// Why it could not be opened or checked.
    pub(crate) problem: Option<MailCryptoProblemV1>,
}

pub(super) fn security_out(security: &Security) -> MailMessageSecurityV1 {
    MailMessageSecurityV1 {
        protocol: security.protocol.into(),
        encrypted: security.encrypted,
        signature: security
            .signature
            .as_ref()
            .map(|signature| MailSignatureV1 {
                state: match signature.state {
                    SignatureState::Good => MailSignatureStateV1::Good,
                    SignatureState::Bad => MailSignatureStateV1::Bad,
                    SignatureState::Expired => MailSignatureStateV1::Expired,
                    SignatureState::ExpiredKey => MailSignatureStateV1::ExpiredKey,
                    SignatureState::Revoked => MailSignatureStateV1::Revoked,
                    SignatureState::UnknownKey => MailSignatureStateV1::UnknownKey,
                    SignatureState::Error => MailSignatureStateV1::Error,
                },
                fingerprint: signature.fingerprint.clone(),
                signer: signature.signer.clone(),
                signer_emails: signature.signer_emails.clone(),
                trusted: signature.trusted,
                matches_sender: signature.matches_sender,
                created: signature.created.map(|at| at as f64),
            }),
        problem: security.problem.map(Into::into),
    }
}

/// Which tools are installed, and whether decrypted mail is searchable.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailCryptoToolsV1 {
    pub(crate) openpgp: bool,
    pub(crate) smime: bool,
    pub(crate) search: bool,
}

/// One key or certificate in the keyring.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq)]
pub(crate) struct MailCryptoKeyV1 {
    pub(crate) protocol: MailCryptoProtocolV1,
    pub(crate) fingerprint: String,
    pub(crate) user_ids: Vec<String>,
    pub(crate) emails: Vec<String>,
    /// Its secret part is in the keyring (the person's own key).
    pub(crate) secret: bool,
    pub(crate) can_encrypt: bool,
    pub(crate) can_sign: bool,
    /// `valid`, `expired`, `revoked`, `disabled` or `invalid`.
    pub(crate) state: String,
    /// `unknown`, `never`, `marginal`, `full` or `ultimate`.
    pub(crate) validity: String,
    /// The person accepted it for encryption in Zephium (OpenPGP).
    pub(crate) accepted: bool,
    /// Usable for encrypting to its addresses right now.
    pub(crate) usable: bool,
    pub(crate) created: Option<f64>,
    pub(crate) expires: Option<f64>,
}

fn key_out(key: &Key, accepted: &HashSet<String>) -> MailCryptoKeyV1 {
    MailCryptoKeyV1 {
        protocol: key.protocol.into(),
        fingerprint: key.fingerprint.clone(),
        user_ids: key.user_ids.clone(),
        emails: key.emails.clone(),
        secret: key.secret,
        can_encrypt: key.can_encrypt,
        can_sign: key.can_sign,
        state: match key.state {
            KeyState::Valid => "valid",
            KeyState::Expired => "expired",
            KeyState::Revoked => "revoked",
            KeyState::Disabled => "disabled",
            KeyState::Invalid => "invalid",
        }
        .to_owned(),
        validity: match key.validity {
            Validity::Unknown => "unknown",
            Validity::Never => "never",
            Validity::Marginal => "marginal",
            Validity::Full => "full",
            Validity::Ultimate => "ultimate",
        }
        .to_owned(),
        accepted: accepted.contains(&key.fingerprint),
        usable: mail_crypto::keys::can_encrypt_to(key, accepted),
        created: key.created.map(|at| at as f64),
        expires: key.expires.map(|at| at as f64),
    }
}

/// What a key import changed.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailCryptoImportV1 {
    pub(crate) considered: u32,
    pub(crate) imported: u32,
    pub(crate) unchanged: u32,
    pub(crate) secret: u32,
}

/// Whether a message to these recipients can be protected as asked.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct MailKeyStatusV1 {
    /// GnuPG for the protocol is installed.
    pub(crate) available: bool,
    /// The sender's own key (to sign, and to read the Sent copy) is there.
    pub(crate) own: bool,
    /// Recipients without a usable key, lower-case.
    pub(crate) missing: Vec<String>,
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

/// The accepted OpenPGP fingerprints (valid hex only).
pub(super) fn accepted() -> HashSet<String> {
    use zephium_core::ports::store::Store;
    APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_ACCEPTED))
        .and_then(|json| serde_json::from_str::<Vec<String>>(&json).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|fingerprint| mail_crypto::fingerprint_ok(fingerprint))
        .map(|fingerprint| fingerprint.to_ascii_uppercase())
        .take(MAX_ACCEPTED)
        .collect()
}

fn store_accepted(fingerprints: &HashSet<String>) -> Result<(), MailError> {
    use zephium_core::ports::store::Store;
    let mut list: Vec<&String> = fingerprints.iter().collect();
    list.sort();
    let json = serde_json::to_string(&list).map_err(|_| MailError::Internal)?;
    if APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING_ACCEPTED.to_owned(), json))
    {
        runtime().engine.set_accepted_keys(fingerprints.clone());
        Ok(())
    } else {
        Err(MailError::Internal)
    }
}

/// True while decrypted mail is indexed for local search.
pub(super) fn search_on() -> bool {
    use zephium_core::ports::store::Store;
    APP_STORE
        .get()
        .and_then(|store| store.app_setting(SETTING_SEARCH))
        .is_some_and(|value| value == "1")
}

/// Indexes the words of a message that was decrypted, while search is on.
/// Best effort: an index failure never fails reading the message.
pub(super) async fn index_if_on(account: &str, folder: &str, uid: u32, body: &MessageBody) {
    let Some(security) = &body.security else {
        return;
    };
    if !security.encrypted || security.problem.is_some() || !search_on() {
        return;
    }
    let text = body.text.clone().or_else(|| {
        body.html
            .as_deref()
            .map(zephium_mail::ask_text::html_to_text)
    });
    let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
        return;
    };
    let (account, folder) = (account.to_owned(), folder.to_owned());
    let _ = db(move |cache| cache.index_decrypted_body(&account, &folder, uid, &text)).await;
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

fn problem_error(problem: CryptoProblem) -> MailErrorV1 {
    MailError::from(problem).into()
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce(&GnuPg) -> Result<T, CryptoProblem> + Send + 'static,
) -> Reply<T> {
    let gnupg = backend();
    tokio::task::spawn_blocking(move || work(&gnupg))
        .await
        .map_err(|_| MailErrorV1::Internal)?
        .map_err(problem_error)
}

/// Which of GnuPG's tools are installed.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_crypto_tools(caller: WebviewWindow) -> Reply<MailCryptoToolsV1> {
    let _permit = gate(&caller, "mail_crypto_tools")?;
    let gnupg = backend();
    Ok(MailCryptoToolsV1 {
        openpgp: gnupg.available(Protocol::OpenPgp),
        smime: gnupg.available(Protocol::Smime),
        search: search_on(),
    })
}

/// The keys (OpenPGP) or certificates (S/MIME) in the keyring.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_crypto_keys(
    caller: WebviewWindow,
    protocol: MailCryptoProtocolV1,
) -> Reply<Vec<MailCryptoKeyV1>> {
    let _permit = gate(&caller, "mail_crypto_keys")?;
    let accepted = accepted();
    let keys = blocking(move |gnupg| gnupg.keys(protocol.into(), false)).await;
    log("crypto_keys", keys.is_ok());
    Ok(keys?.iter().map(|key| key_out(key, &accepted)).collect())
}

fn import_out(summary: mail_crypto::ImportSummary) -> MailCryptoImportV1 {
    MailCryptoImportV1 {
        considered: summary.considered,
        imported: summary.imported,
        unchanged: summary.unchanged,
        secret: summary.secret,
    }
}

/// Imports keys or certificates from a file the person picks. `None` when
/// they cancelled. A secret key or a PKCS #12 file asks for its passphrase
/// in GnuPG's own prompt.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_crypto_import_file(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    protocol: MailCryptoProtocolV1,
) -> Reply<Option<MailCryptoImportV1>> {
    use tauri_plugin_dialog::DialogExt;
    let _permit = gate(&caller, "mail_crypto_import_file")?;
    let (name, extensions): (&str, &[&str]) = match protocol {
        MailCryptoProtocolV1::OpenPgp => ("OpenPGP", &["asc", "gpg", "pgp", "key"]),
        MailCryptoProtocolV1::Smime => ("S/MIME", &["pem", "crt", "cer", "der", "p12", "pfx"]),
    };
    let dialog = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        dialog
            .dialog()
            .file()
            .add_filter(name, extensions)
            .blocking_pick_file()
    })
    .await
    .map_err(|_| MailErrorV1::Internal)?;
    let Some(path) = picked.and_then(|picked| picked.into_path().ok()) else {
        return Ok(None);
    };
    let bytes = tokio::task::spawn_blocking(move || read_key_file(&path))
        .await
        .map_err(|_| MailErrorV1::Internal)??;
    let outcome = blocking(move |gnupg| gnupg.import(protocol.into(), &bytes)).await;
    log("crypto_import", outcome.is_ok());
    Ok(Some(import_out(outcome?)))
}

fn read_key_file(path: &std::path::Path) -> Reply<Vec<u8>> {
    use std::io::Read as _;
    let meta = std::fs::metadata(path).map_err(|_| MailErrorV1::NotFound)?;
    if !meta.is_file() || meta.len() > mail_crypto::MAX_IMPORT_BYTES as u64 {
        return Err(MailErrorV1::TooLarge);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| MailErrorV1::NotFound)?
        .take(mail_crypto::MAX_IMPORT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| MailErrorV1::InvalidInput)?;
    if bytes.len() > mail_crypto::MAX_IMPORT_BYTES {
        return Err(MailErrorV1::TooLarge);
    }
    Ok(bytes)
}

/// Imports a pasted key or certificate (ASCII armor or PEM).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_crypto_import_text(
    caller: WebviewWindow,
    protocol: MailCryptoProtocolV1,
    text: String,
) -> Reply<MailCryptoImportV1> {
    let _permit = gate(&caller, "mail_crypto_import_text")?;
    if text.len() > MAX_PASTED_KEY_BYTES {
        return Err(MailErrorV1::TooLarge);
    }
    if text.trim().is_empty() || text.contains('\0') {
        return Err(MailErrorV1::InvalidInput);
    }
    let outcome = blocking(move |gnupg| gnupg.import(protocol.into(), text.as_bytes())).await;
    log("crypto_import", outcome.is_ok());
    outcome.map(import_out)
}

/// Saves one public key or certificate where the person picks. `cancelled`
/// when they did not pick a place.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_crypto_export(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    protocol: MailCryptoProtocolV1,
    fingerprint: String,
) -> Reply<MailSaveOutcomeV1> {
    use tauri_plugin_dialog::DialogExt;
    let _permit = gate(&caller, "mail_crypto_export")?;
    if !mail_crypto::fingerprint_ok(&fingerprint) {
        return Err(MailErrorV1::InvalidInput);
    }
    let wanted = fingerprint.clone();
    let bytes = blocking(move |gnupg| gnupg.export(protocol.into(), &wanted)).await?;
    let (name, extension) = match protocol {
        MailCryptoProtocolV1::OpenPgp => ("OpenPGP", "asc"),
        MailCryptoProtocolV1::Smime => ("S/MIME", "pem"),
    };
    let file = format!(
        "{}.{extension}",
        &fingerprint[fingerprint.len().saturating_sub(16)..]
    );
    let dialog = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        dialog
            .dialog()
            .file()
            .add_filter(name, &[extension])
            .set_file_name(&file)
            .blocking_save_file()
    })
    .await
    .map_err(|_| MailErrorV1::Internal)?;
    let Some(path) = picked.and_then(|picked| picked.into_path().ok()) else {
        return Ok(MailSaveOutcomeV1::Cancelled);
    };
    tokio::task::spawn_blocking(move || std::fs::write(path, bytes))
        .await
        .map_err(|_| MailErrorV1::Internal)?
        .map_err(|_| MailErrorV1::Internal)?;
    log("crypto_export", true);
    Ok(MailSaveOutcomeV1::Saved)
}

/// Removes one public key or certificate from the keyring. The person's own
/// keys (with a secret part) are refused.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_crypto_delete(
    caller: WebviewWindow,
    protocol: MailCryptoProtocolV1,
    fingerprint: String,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_crypto_delete")?;
    if !mail_crypto::fingerprint_ok(&fingerprint) {
        return Err(MailErrorV1::InvalidInput);
    }
    let wanted = fingerprint.to_ascii_uppercase();
    let outcome = blocking(move |gnupg| gnupg.delete(protocol.into(), &wanted)).await;
    log("crypto_delete", outcome.is_ok());
    outcome?;
    let mut list = accepted();
    if list.remove(&fingerprint.to_ascii_uppercase()) {
        store_accepted(&list).map_err(MailErrorV1::from)?;
    }
    Ok(())
}

/// Accepts (or stops accepting) an OpenPGP key for encrypting to its
/// addresses, after the person compared its fingerprint.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_crypto_accept(
    caller: WebviewWindow,
    fingerprint: String,
    accepted_key: bool,
) -> Reply<()> {
    let _permit = gate(&caller, "mail_crypto_accept")?;
    if !mail_crypto::fingerprint_ok(&fingerprint) {
        return Err(MailErrorV1::InvalidInput);
    }
    let fingerprint = fingerprint.to_ascii_uppercase();
    let mut list = accepted();
    let changed = if accepted_key {
        if list.len() >= MAX_ACCEPTED && !list.contains(&fingerprint) {
            return Err(MailErrorV1::TooLarge);
        }
        list.insert(fingerprint)
    } else {
        list.remove(&fingerprint)
    };
    if changed {
        store_accepted(&list).map_err(MailErrorV1::from)?;
    }
    Ok(())
}

/// Whether a message from `account` to these recipients can be protected as
/// asked: GnuPG present, the sender's key, and a key per recipient.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_crypto_key_status(
    caller: WebviewWindow,
    account: String,
    to: Vec<MailAddressV1>,
    cc: Vec<MailAddressV1>,
    bcc: Vec<MailAddressV1>,
    protection: MailProtectionV1,
) -> Reply<MailKeyStatusV1> {
    let _permit = gate(&caller, "mail_crypto_key_status")?;
    if to.len() + cc.len() + bcc.len() > zephium_mail::limits::MAX_ADDRESSES {
        return Err(MailErrorV1::TooLarge);
    }
    let account = load_account(&account).await?;
    let draft = Draft {
        to: to.iter().map(address_in).collect(),
        cc: cc.iter().map(address_in).collect(),
        bcc: bcc.iter().map(address_in).collect(),
        ..Draft::default()
    };
    let outcome = runtime()
        .engine
        .key_plan(&account, &draft, protection.into())
        .await;
    log("crypto_key_status", outcome.is_ok());
    match outcome {
        Ok(plan) => Ok(MailKeyStatusV1 {
            available: true,
            own: !plan.own_missing,
            missing: plan.missing,
        }),
        Err(MailError::CryptoUnavailable) => Ok(MailKeyStatusV1 {
            available: false,
            own: false,
            missing: Vec::new(),
        }),
        Err(error) => Err(error.into()),
    }
}

/// Switches local search of decrypted mail on or off. Switching it off
/// forgets every word indexed so far.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_crypto_set_search(caller: WebviewWindow, on: bool) -> Reply<()> {
    use zephium_core::ports::store::Store;
    let _permit = gate(&caller, "mail_crypto_set_search")?;
    let stored = APP_STORE.get().is_some_and(|store| {
        store.set_app_setting(
            SETTING_SEARCH.to_owned(),
            if on { "1" } else { "0" }.to_owned(),
        )
    });
    if !stored {
        return Err(MailErrorV1::Internal);
    }
    if !on {
        db(|cache| cache.clear_decrypted_index()).await?;
    }
    log("crypto_set_search", true);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocols_travel_by_their_short_names() {
        assert_eq!(
            serde_json::to_string(&MailCryptoProtocolV1::OpenPgp).unwrap(),
            "\"openpgp\""
        );
        let protection: MailProtectionV1 =
            serde_json::from_str(r#"{"protocol":"smime","sign":true,"encrypt":false}"#).unwrap();
        let protection: Protection = protection.into();
        assert_eq!(protection.protocol, Protocol::Smime);
        assert!(protection.sign && !protection.encrypt);
    }

    #[test]
    fn a_key_says_whether_it_can_be_used() {
        let key = Key {
            protocol: Protocol::OpenPgp,
            fingerprint: "A".repeat(40),
            user_ids: vec!["Ann <ann@x.org>".into()],
            emails: vec!["ann@x.org".into()],
            secret: false,
            can_encrypt: true,
            can_sign: true,
            state: KeyState::Valid,
            validity: Validity::Unknown,
            created: Some(1),
            expires: None,
        };
        let out = key_out(&key, &HashSet::new());
        assert!(!out.usable && !out.accepted);
        assert_eq!(
            (out.state.as_str(), out.validity.as_str()),
            ("valid", "unknown")
        );
        let accepted: HashSet<String> = ["A".repeat(40)].into_iter().collect();
        let out = key_out(&key, &accepted);
        assert!(out.usable && out.accepted);
    }

    #[test]
    fn security_reaches_the_frame_without_loss() {
        let security = Security {
            protocol: Protocol::OpenPgp,
            encrypted: true,
            signature: Some(zephium_mail::crypto::Signature {
                state: SignatureState::UnknownKey,
                fingerprint: None,
                signer: None,
                signer_emails: Vec::new(),
                trusted: false,
                matches_sender: false,
                created: Some(10),
            }),
            problem: Some(CryptoProblem::Cancelled),
        };
        let out = security_out(&security);
        assert_eq!(out.protocol, MailCryptoProtocolV1::OpenPgp);
        assert_eq!(
            out.signature.unwrap().state,
            MailSignatureStateV1::UnknownKey
        );
        assert_eq!(out.problem, Some(MailCryptoProblemV1::Cancelled));
    }
}
