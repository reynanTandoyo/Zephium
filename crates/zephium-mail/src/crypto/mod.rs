//! OpenPGP and S/MIME (T-712): signing, encrypting, decrypting and verifying
//! through the GnuPG installed on the computer (`gpg` for OpenPGP, `gpgsm`
//! for S/MIME), the way GPGME-based mail programs do it.
//!
//! No OpenPGP or CMS library is built in: the Rust OpenPGP stacks are either
//! LGPL or need the `rsa` crate with an open timing advisory, both outside
//! the dependency policy. Keys and certificates therefore live in the
//! person's GnuPG keyring, shared with Kleopatra, Thunderbird's GnuPG mode
//! and the command line, and passphrases are asked by GnuPG's own pinentry.
//!
//! [`Crypto`] is the boundary: [`gnupg::GnuPg`] is the real one and tests use
//! fakes. [`mime`] wraps outgoing messages (RFC 3156 PGP/MIME, RFC 8551
//! S/MIME) and opens incoming ones; [`keys`] picks keys for addresses.

use serde::{Deserialize, Serialize};

pub mod colons;
pub mod gnupg;
pub mod keys;
pub mod mime;
pub mod status;

#[cfg(test)]
mod roundtrip;

/// Longest text a key import takes, in bytes. Public keys with many
/// signatures run to a few hundred KiB.
pub const MAX_IMPORT_BYTES: usize = 1024 * 1024;
/// Most keys or certificates one listing returns.
pub const MAX_KEYS: usize = 2_000;
/// Most recipients one encryption names (the message limit is 100, plus
/// the sender's own key).
pub const MAX_ENCRYPT_RECIPIENTS: usize = 101;

/// Which standard protects a message.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    /// OpenPGP (PGP/MIME, RFC 3156, or inline PGP when reading).
    OpenPgp,
    /// S/MIME (RFC 8551) with X.509 certificates.
    Smime,
}

/// What the person asked for on an outgoing message.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Protection {
    /// The standard to use.
    pub protocol: Protocol,
    /// Sign with the sender's own key.
    pub sign: bool,
    /// Encrypt to every recipient and to the sender.
    pub encrypt: bool,
}

impl Protection {
    /// True when nothing is asked for.
    #[must_use]
    pub fn is_none(self) -> bool {
        !self.sign && !self.encrypt
    }
}

/// What a signature check found.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureState {
    /// The signature is valid.
    Good,
    /// The message was changed after signing, or the signature is forged.
    Bad,
    /// A valid signature that has expired.
    Expired,
    /// Made with a key that has since expired.
    ExpiredKey,
    /// Made with a key that has been revoked.
    Revoked,
    /// The signer's key or certificate is not in the keyring.
    UnknownKey,
    /// The signature could not be checked.
    Error,
}

/// One checked signature.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Signature {
    /// The outcome.
    pub state: SignatureState,
    /// Fingerprint of the signing key or certificate, upper-case hex.
    pub fingerprint: Option<String>,
    /// The signer as the key names them (user ID or subject), bounded.
    pub signer: Option<String>,
    /// The signer's addresses from the key, lower-case.
    #[serde(default)]
    pub signer_emails: Vec<String>,
    /// True when GnuPG trusts the key fully (web of trust, a certificate
    /// chain to a trusted root, or the person's own key).
    pub trusted: bool,
    /// True when one of the signer's addresses is the message's From
    /// address. Set by [`mime::open`]; false for a signature by someone else.
    #[serde(default)]
    pub matches_sender: bool,
    /// When it was made, seconds since the epoch, if known.
    pub created: Option<i64>,
}

/// Why a message could not be opened or protected.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CryptoProblem {
    /// GnuPG is not installed, or not this part of it.
    NoTool,
    /// None of the person's secret keys can open it.
    NoSecretKey,
    /// GnuPG could not decrypt it (damaged, or not for a key here).
    DecryptFailed,
    /// The protected parts are malformed.
    Malformed,
    /// The person cancelled the passphrase prompt, or it was wrong.
    Cancelled,
    /// GnuPG did not finish in time.
    Timeout,
    /// The input or output is over a size bound.
    TooLarge,
    /// The key or certificate is not in the keyring.
    NotFound,
    /// GnuPG refused the request.
    Refused,
}

/// The protection a received message had, for the reading pane.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Security {
    /// The standard.
    pub protocol: Protocol,
    /// True when the message was encrypted (whether or not it opened).
    pub encrypted: bool,
    /// The signature, when the message was signed.
    pub signature: Option<Signature>,
    /// Why the message could not be opened or checked, if it could not.
    pub problem: Option<CryptoProblem>,
}

/// What decrypting gave.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decrypted {
    /// The plain bytes.
    pub plain: Vec<u8>,
    /// The signature that was inside the encryption, if any.
    pub signature: Option<Signature>,
}

/// What signing gave.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Signed {
    /// The detached signature: ASCII armor for OpenPGP, DER for S/MIME.
    pub signature: Vec<u8>,
    /// The `micalg` parameter for `multipart/signed`, such as `pgp-sha256`
    /// or `sha-256`.
    pub micalg: String,
}

/// How far a key is trusted to belong to its user IDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Validity {
    /// Nothing is known.
    Unknown,
    /// Explicitly not trusted.
    Never,
    /// Partly trusted.
    Marginal,
    /// Fully trusted.
    Full,
    /// The person's own key.
    Ultimate,
}

/// Whether a key may be used at all.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyState {
    /// Usable.
    Valid,
    /// Past its expiry.
    Expired,
    /// Revoked by its owner.
    Revoked,
    /// Switched off in the keyring.
    Disabled,
    /// Broken or not usable.
    Invalid,
}

/// One key (OpenPGP) or certificate (S/MIME) in the keyring.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// The standard.
    pub protocol: Protocol,
    /// Fingerprint, upper-case hex (40 or 64 characters).
    pub fingerprint: String,
    /// User IDs (OpenPGP) or subject and alternative names (S/MIME), bounded.
    pub user_ids: Vec<String>,
    /// Addresses found in them, lower-case, each once.
    pub emails: Vec<String>,
    /// True when its secret part is in the keyring.
    pub secret: bool,
    /// True when it (or a subkey) can encrypt.
    pub can_encrypt: bool,
    /// True when it (or a subkey) can sign.
    pub can_sign: bool,
    /// Whether it may be used.
    pub state: KeyState,
    /// How far it is trusted.
    pub validity: Validity,
    /// Created, seconds since the epoch.
    pub created: Option<i64>,
    /// Expires, seconds since the epoch; `None` never.
    pub expires: Option<i64>,
}

/// What an import changed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ImportSummary {
    /// Keys or certificates read.
    pub considered: u32,
    /// New or changed ones.
    pub imported: u32,
    /// Ones already present unchanged.
    pub unchanged: u32,
    /// Secret keys among them.
    pub secret: u32,
}

/// One encryption recipient.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recipient {
    /// The key's fingerprint, checked hex.
    pub fingerprint: String,
    /// True to leave the key ID out of the message (Bcc), where supported.
    pub hidden: bool,
}

/// The crypto boundary. Every call is blocking (it runs a child process):
/// call it from a blocking thread.
pub trait Crypto: Send + Sync {
    /// True when the tool for `protocol` is installed.
    fn available(&self, protocol: Protocol) -> bool;
    /// Decrypts an OpenPGP message (armored or binary) or an S/MIME
    /// enveloped-data (DER), checking a signature inside it.
    fn decrypt(&self, protocol: Protocol, input: &[u8]) -> Result<Decrypted, CryptoProblem>;
    /// Checks a detached signature over `data`.
    fn verify_detached(
        &self,
        protocol: Protocol,
        data: &[u8],
        signature: &[u8],
    ) -> Result<Signature, CryptoProblem>;
    /// Checks a signature that carries its content (an OpenPGP signed or
    /// clear-signed message, an S/MIME opaque signed-data) and returns it.
    fn verify_opaque(
        &self,
        protocol: Protocol,
        input: &[u8],
    ) -> Result<(Vec<u8>, Signature), CryptoProblem>;
    /// Makes a detached signature over `data` with the key `signer`.
    fn sign_detached(
        &self,
        protocol: Protocol,
        signer: &str,
        data: &[u8],
    ) -> Result<Signed, CryptoProblem>;
    /// Encrypts `data` to `recipients`, signing it too with `signer` when
    /// given (OpenPGP only; S/MIME signs first, see [`mime::protect`]).
    /// OpenPGP output is armored, S/MIME output is DER.
    fn encrypt(
        &self,
        protocol: Protocol,
        recipients: &[Recipient],
        signer: Option<&str>,
        data: &[u8],
    ) -> Result<Vec<u8>, CryptoProblem>;
    /// The keys (or, with `secret`, only those with a secret part).
    fn keys(&self, protocol: Protocol, secret: bool) -> Result<Vec<Key>, CryptoProblem>;
    /// Imports keys or certificates (armored, binary, PEM, DER or PKCS #12).
    fn import(&self, protocol: Protocol, data: &[u8]) -> Result<ImportSummary, CryptoProblem>;
    /// Exports one public key (armored) or certificate (PEM).
    fn export(&self, protocol: Protocol, fingerprint: &str) -> Result<Vec<u8>, CryptoProblem>;
    /// Removes one public key or certificate. A key with a secret part is
    /// refused: that belongs to the keyring's own tools.
    fn delete(&self, protocol: Protocol, fingerprint: &str) -> Result<(), CryptoProblem>;
}

/// True for an upper- or lower-case hex fingerprint of 40 (v4 OpenPGP,
/// SHA-1 X.509) or 64 (v5/v6 OpenPGP) characters. Only such strings ever
/// reach GnuPG's command line.
#[must_use]
pub fn fingerprint_ok(fingerprint: &str) -> bool {
    matches!(fingerprint.len(), 40 | 64) && fingerprint.bytes().all(|b| b.is_ascii_hexdigit())
}
