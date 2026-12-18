//! Per-app keys for outside AI apps (T-989): real random keys, the key check
//! kept in the database, and the HMAC proof of the bridge handshake.
//! A key is never printed, serialized or shown: `Debug` is redacted.

use std::fmt;

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// Domain prefix of every proof, so a proof cannot be reused elsewhere.
const PROOF_DOMAIN: &str = "zephium-mcp-v1|";

/// A 256-bit per-app secret key. No `Display`, no `Serialize`.
#[derive(Clone)]
pub struct AppKey([u8; 32]);

impl fmt::Debug for AppKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AppKey(<redacted>)")
    }
}

/// Lowercase hex of `bytes`.
pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn hex_nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// Decodes lowercase hex; `None` for odd length or any other character.
pub(crate) fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    bytes
        .chunks_exact(2)
        .map(|pair| Some((hex_nibble(pair[0])? << 4) | hex_nibble(pair[1])?))
        .collect()
}

fn random_hex(len: usize) -> Option<String> {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).ok()?;
    Some(hex_encode(&bytes))
}

fn is_lower_hex(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|c| hex_nibble(c).is_some())
}

impl AppKey {
    /// A fresh key from the OS random source; `None` if it is unavailable.
    pub fn generate() -> Option<Self> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).ok()?;
        Some(Self(bytes))
    }

    /// The key as 64 lowercase hex characters, for the credential store only.
    pub fn to_hex(&self) -> String {
        hex_encode(&self.0)
    }

    /// Exactly 64 lowercase hex characters, else `None`.
    pub fn from_hex(text: &str) -> Option<Self> {
        if !is_lower_hex(text, 64) {
            return None;
        }
        let bytes = hex_decode(text)?;
        let key: [u8; 32] = bytes.try_into().ok()?;
        Some(Self(key))
    }

    /// First 16 hex characters of SHA-256 of the key, to spot a stale credential.
    pub fn check(&self) -> String {
        let digest = Sha256::digest(self.0);
        hex_encode(&digest[..8])
    }

    fn mac(&self, app_id: &str, nonce: &str) -> Option<HmacSha256> {
        let mut mac = HmacSha256::new_from_slice(&self.0).ok()?;
        mac.update(PROOF_DOMAIN.as_bytes());
        mac.update(app_id.as_bytes());
        mac.update(b"|");
        mac.update(nonce.as_bytes());
        Some(mac)
    }

    /// Hex HMAC-SHA256 of `"zephium-mcp-v1|<app_id>|<nonce>"` under this key.
    pub fn proof(&self, app_id: &str, nonce: &str) -> String {
        self.mac(app_id, nonce)
            .map(|mac| hex_encode(&mac.finalize().into_bytes()))
            .unwrap_or_default()
    }

    /// Constant-time check of a hex proof; `false` on any malformed input.
    pub fn verify(&self, app_id: &str, nonce: &str, proof_hex: &str) -> bool {
        let Some(tag) = hex_decode(proof_hex) else {
            return false;
        };
        if tag.is_empty() {
            return false;
        }
        self.mac(app_id, nonce)
            .is_some_and(|mac| mac.verify_slice(&tag).is_ok())
    }
}

/// A new app id: 12 random bytes as 24 lowercase hex characters.
pub fn new_app_id() -> Option<String> {
    random_hex(12)
}

pub fn app_id_ok(id: &str) -> bool {
    is_lower_hex(id, 24)
}

/// An app identity such as `app.zephium.custom`: 3..=64 characters of
/// `a-z 0-9 . -`, not starting or ending with `.` or `-`.
pub fn identity_ok(identity: &str) -> bool {
    let bytes = identity.as_bytes();
    if !(3..=64).contains(&bytes.len()) {
        return false;
    }
    let edge_ok = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    let inner_ok = |c: u8| edge_ok(c) || c == b'.' || c == b'-';
    edge_ok(bytes[0]) && edge_ok(bytes[bytes.len() - 1]) && bytes.iter().all(|&c| inner_ok(c))
}

/// The credential-store target of one app's key.
pub fn credential_target(identity: &str, app_id: &str) -> Option<String> {
    (identity_ok(identity) && app_id_ok(app_id)).then(|| format!("{identity}.mcp-server.{app_id}"))
}

/// A fresh handshake nonce: 32 random bytes as 64 lowercase hex characters.
pub fn new_nonce() -> Option<String> {
    random_hex(32)
}

/// Whether `nonce` has the shape [`new_nonce`] makes.
pub(crate) fn nonce_ok(nonce: &str) -> bool {
    is_lower_hex(nonce, 64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "0123456789abcdef01234567";

    fn key() -> AppKey {
        AppKey::generate().expect("random")
    }

    #[test]
    fn proof_verifies() {
        let key = key();
        let nonce = new_nonce().expect("random");
        let proof = key.proof(APP, &nonce);
        assert_eq!(proof.len(), 64);
        assert!(key.verify(APP, &nonce, &proof));
    }

    #[test]
    fn wrong_key_nonce_or_app_fail() {
        let key = key();
        let nonce = new_nonce().expect("random");
        let proof = key.proof(APP, &nonce);
        assert!(!self::key().verify(APP, &nonce, &proof));
        let other_nonce = new_nonce().expect("random");
        assert!(!key.verify(APP, &other_nonce, &proof));
        assert!(!key.verify("fedcba987654321012345678", &nonce, &proof));
    }

    #[test]
    fn malformed_proofs_fail() {
        let key = key();
        let nonce = new_nonce().expect("random");
        let proof = key.proof(APP, &nonce);
        assert!(!key.verify(APP, &nonce, ""));
        assert!(!key.verify(APP, &nonce, "zz"));
        assert!(!key.verify(APP, &nonce, "abc"));
        assert!(!key.verify(APP, &nonce, &proof[..62]));
        assert!(!key.verify(APP, &nonce, &proof.to_uppercase()));
        assert!(!key.verify(APP, &nonce, &format!("{proof}00")));
    }

    #[test]
    fn debug_never_shows_the_key() {
        let key = key();
        let shown = format!("{key:?}");
        assert_eq!(shown, "AppKey(<redacted>)");
        assert!(!shown.contains(&key.to_hex()));
    }

    #[test]
    fn hex_round_trip_and_strictness() {
        let key = key();
        let hex = key.to_hex();
        assert_eq!(hex.len(), 64);
        let back = AppKey::from_hex(&hex).expect("round trip");
        assert_eq!(back.to_hex(), hex);
        assert_eq!(back.check(), key.check());
        assert_eq!(key.check().len(), 16);
        assert!(AppKey::from_hex(&hex[..62]).is_none());
        assert!(AppKey::from_hex(&format!("{hex}0")).is_none());
        assert!(AppKey::from_hex(&hex.to_uppercase()).is_none());
        assert!(AppKey::from_hex(&"g".repeat(64)).is_none());
        assert!(AppKey::from_hex("").is_none());
    }

    #[test]
    fn two_keys_differ() {
        assert_ne!(key().to_hex(), key().to_hex());
        assert_ne!(new_app_id(), new_app_id());
    }

    #[test]
    fn app_ids_and_identities() {
        let id = new_app_id().expect("random");
        assert!(app_id_ok(&id));
        assert!(!app_id_ok(""));
        assert!(!app_id_ok(&id[..23]));
        assert!(!app_id_ok("0123456789ABCDEF01234567"));
        assert!(!app_id_ok("0123456789abcdef0123456g"));
        assert!(identity_ok("app.zephium.custom"));
        assert!(identity_ok("app.zephium.dev"));
        assert!(!identity_ok("ab"));
        assert!(!identity_ok(".app.zephium"));
        assert!(!identity_ok("app.zephium-"));
        assert!(!identity_ok("App.zephium"));
        assert!(!identity_ok("app/zephium"));
        assert!(!identity_ok("app zephium"));
        assert!(!identity_ok(&"a".repeat(65)));
        assert!(identity_ok(&"a".repeat(64)));
    }

    #[test]
    fn credential_target_refuses_bad_input() {
        assert_eq!(
            credential_target("app.zephium.custom", APP).as_deref(),
            Some("app.zephium.custom.mcp-server.0123456789abcdef01234567")
        );
        assert!(credential_target("bad identity", APP).is_none());
        assert!(credential_target("app.zephium.custom", "short").is_none());
        assert!(credential_target("app.zephium.custom", "").is_none());
    }
}
