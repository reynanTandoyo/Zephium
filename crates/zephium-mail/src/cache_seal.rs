//! Seals cached mail bodies at rest using AES-256-GCM.
//!
//! The 32-byte encryption key is stored only in the OS vault under
//! [`KEY_TARGET`] (`app.zephium.mail-cache|key`), never in the SQLite store.
//! Each sealed body has the byte layout:
//! `[VERSION (1 byte) | 96-bit nonce (12 bytes) | ciphertext + 16-byte tag]`,
//! with associated data binding the ciphertext to `(account_id, folder, uid)`.

use std::fmt;
use std::sync::Mutex;

use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use zeroize::Zeroizing;

use crate::error::{MailError, Result};

/// Vault target under which the mail cache key is stored.
pub const KEY_TARGET: &str = "app.zephium.mail-cache|key";
/// Vault entry of the key that seals messages scheduled to be sent later
/// (T-706). Its own key, so clearing the cache leaves them readable.
pub const SCHEDULED_KEY_TARGET: &str = "app.zephium.mail-scheduled|key";
/// Sealed format version byte.
pub const VERSION: u8 = 1;
const TAG_LEN: usize = 16;
/// Minimum byte overhead of a sealed payload (version + nonce + GCM tag).
pub const OVERHEAD: usize = 1 + NONCE_LEN + TAG_LEN;

/// A 256-bit AES-GCM key for sealing cached mail bodies.
#[derive(Clone)]
pub struct CacheKey(Zeroizing<[u8; 32]>);

impl fmt::Debug for CacheKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CacheKey").finish_non_exhaustive()
    }
}

impl CacheKey {
    /// Generates a fresh random 256-bit key.
    ///
    /// # Errors
    ///
    /// Returns [`MailError::Internal`] if the OS RNG fails.
    pub fn generate() -> Result<Self> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        SystemRandom::new()
            .fill(&mut *bytes)
            .map_err(|_| MailError::Internal)?;
        Ok(Self(bytes))
    }

    /// Constructs a key from raw bytes.
    ///
    /// # Errors
    ///
    /// Returns [`MailError::Credentials`] if `bytes` is not 32 bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let arr: [u8; 32] = bytes.try_into().map_err(|_| MailError::Credentials)?;
        Ok(Self(Zeroizing::new(arr)))
    }
}

/// Builds the associated data binding a sealed body to its cache row.
#[must_use]
pub fn context(account_id: &str, folder: &str, uid: u32) -> Vec<u8> {
    let uid_str = uid.to_string();
    let mut out = Vec::with_capacity(account_id.len() + 1 + folder.len() + 1 + uid_str.len());
    out.extend_from_slice(account_id.as_bytes());
    out.push(0);
    out.extend_from_slice(folder.as_bytes());
    out.push(0);
    out.extend_from_slice(uid_str.as_bytes());
    out
}

/// Encrypts and authenticates `plain` under `key` and `context`.
///
/// # Errors
///
/// Returns [`MailError::Internal`] if nonce generation or encryption fails.
pub fn seal(key: &CacheKey, context: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let mut nonce_bytes = [0u8; NONCE_LEN];
    SystemRandom::new()
        .fill(&mut nonce_bytes)
        .map_err(|_| MailError::Internal)?;

    let unbound = UnboundKey::new(&AES_256_GCM, &*key.0).map_err(|_| MailError::Internal)?;
    let aead_key = LessSafeKey::new(unbound);

    let mut buffer = Vec::with_capacity(plain.len() + TAG_LEN);
    buffer.extend_from_slice(plain);
    aead_key
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(context),
            &mut buffer,
        )
        .map_err(|_| MailError::Internal)?;

    let mut out = Vec::with_capacity(1 + NONCE_LEN + buffer.len());
    out.push(VERSION);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&buffer);
    Ok(out)
}

/// Decrypts and verifies `sealed` under `key` and `context`.
///
/// # Errors
///
/// Returns [`MailError::InvalidInput`] if the payload is malformed, truncated,
/// has an unsupported version, or fails authentication.
pub fn open(key: &CacheKey, context: &[u8], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if sealed.len() < OVERHEAD || sealed[0] != VERSION {
        return Err(MailError::InvalidInput);
    }
    let nonce_bytes: [u8; NONCE_LEN] = sealed[1..1 + NONCE_LEN]
        .try_into()
        .map_err(|_| MailError::InvalidInput)?;

    let unbound = UnboundKey::new(&AES_256_GCM, &*key.0).map_err(|_| MailError::InvalidInput)?;
    let aead_key = LessSafeKey::new(unbound);

    let mut buffer = Zeroizing::new(sealed[1 + NONCE_LEN..].to_vec());
    let plain_len = aead_key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(context),
            &mut buffer,
        )
        .map_err(|_| MailError::InvalidInput)?
        .len();
    buffer.truncate(plain_len);
    Ok(buffer)
}

/// Persistence backend for the mail cache encryption key.
pub trait KeyVault: Send + Sync {
    /// Loads the stored cache key, or `None` if none has been saved yet.
    ///
    /// # Errors
    ///
    /// Returns [`MailError::Credentials`] if the vault cannot be read or the
    /// stored key is invalid.
    fn load(&self) -> Result<Option<CacheKey>>;

    /// Stores `key` in the vault.
    ///
    /// # Errors
    ///
    /// Returns [`MailError::Credentials`] if the vault write fails.
    fn save(&self, key: &CacheKey) -> Result<()>;

    /// Removes the stored key; a missing key is treated as success.
    ///
    /// # Errors
    ///
    /// Returns [`MailError::Credentials`] if the vault delete fails.
    fn remove(&self) -> Result<()>;
}

/// OS credential store backend for [`KeyVault`]: the cache key.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsKeyVault;

/// OS credential store backend for [`KeyVault`]: the scheduled-mail key (T-706).
#[derive(Clone, Copy, Debug, Default)]
pub struct ScheduledKeyVault;

#[cfg(any(windows, target_os = "macos"))]
fn os_load(target: &str) -> Result<Option<CacheKey>> {
    let _turn = zephium_credentials::turn()?;
    match zephium_credentials::read(target) {
        Ok(bytes) => CacheKey::from_bytes(&bytes).map(Some),
        Err(zephium_credentials::VaultError::Missing) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn os_save(target: &str, key: &CacheKey) -> Result<()> {
    let _turn = zephium_credentials::turn()?;
    zephium_credentials::write(target, &*key.0)?;
    Ok(())
}

#[cfg(any(windows, target_os = "macos"))]
fn os_remove(target: &str) -> Result<()> {
    let _turn = zephium_credentials::turn()?;
    match zephium_credentials::delete(target) {
        Ok(()) | Err(zephium_credentials::VaultError::Missing) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_load(_target: &str) -> Result<Option<CacheKey>> {
    Err(MailError::Unsupported)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_save(_target: &str, _key: &CacheKey) -> Result<()> {
    Err(MailError::Unsupported)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_remove(_target: &str) -> Result<()> {
    Err(MailError::Unsupported)
}

impl KeyVault for OsKeyVault {
    fn load(&self) -> Result<Option<CacheKey>> {
        os_load(KEY_TARGET)
    }

    fn save(&self, key: &CacheKey) -> Result<()> {
        os_save(KEY_TARGET, key)
    }

    fn remove(&self) -> Result<()> {
        os_remove(KEY_TARGET)
    }
}

impl KeyVault for ScheduledKeyVault {
    fn load(&self) -> Result<Option<CacheKey>> {
        os_load(SCHEDULED_KEY_TARGET)
    }

    fn save(&self, key: &CacheKey) -> Result<()> {
        os_save(SCHEDULED_KEY_TARGET, key)
    }

    fn remove(&self) -> Result<()> {
        os_remove(SCHEDULED_KEY_TARGET)
    }
}

/// In-memory [`KeyVault`] for unit tests.
#[derive(Debug, Default)]
pub struct MemoryKeyVault(Mutex<Option<Zeroizing<[u8; 32]>>>);

impl KeyVault for MemoryKeyVault {
    fn load(&self) -> Result<Option<CacheKey>> {
        let guard = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(guard.as_ref().map(|bytes| CacheKey(bytes.clone())))
    }

    fn save(&self, key: &CacheKey) -> Result<()> {
        let mut guard = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(key.0.clone());
        Ok(())
    }

    fn remove(&self) -> Result<()> {
        let mut guard = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = None;
        Ok(())
    }
}

/// Loads the cache key from `vault`, or generates, stores and returns a new one.
///
/// # Errors
///
/// Returns an error if the vault read/write or key generation fails.
pub fn load_or_create(vault: &dyn KeyVault) -> Result<CacheKey> {
    if let Some(existing) = vault.load()? {
        return Ok(existing);
    }
    let fresh = CacheKey::generate()?;
    vault.save(&fresh)?;
    Ok(fresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_body_opens_only_with_its_key_and_context() {
        let key1 = CacheKey::generate().unwrap();
        let key2 = CacheKey::generate().unwrap();
        let ctx1 = context("acc-1", "INBOX", 42);
        let ctx2 = context("acc-1", "INBOX", 43);
        let plain = b"hello secret mail body";

        let sealed = seal(&key1, &ctx1, plain).unwrap();
        assert_eq!(&*open(&key1, &ctx1, &sealed).unwrap(), plain);

        assert_eq!(open(&key2, &ctx1, &sealed), Err(MailError::InvalidInput));
        assert_eq!(open(&key1, &ctx2, &sealed), Err(MailError::InvalidInput));

        let mut flipped = sealed.clone();
        let last = flipped.len() - 1;
        flipped[last] ^= 0x01;
        assert_eq!(open(&key1, &ctx1, &flipped), Err(MailError::InvalidInput));

        assert_eq!(
            open(&key1, &ctx1, &sealed[..sealed.len() - 1]),
            Err(MailError::InvalidInput)
        );
        assert_eq!(open(&key1, &ctx1, &[]), Err(MailError::InvalidInput));

        let mut v2 = sealed;
        v2[0] = 2;
        assert_eq!(open(&key1, &ctx1, &v2), Err(MailError::InvalidInput));
    }

    #[test]
    fn sealing_twice_gives_different_bytes_without_the_plain_text() {
        let key = CacheKey::generate().unwrap();
        let ctx = context("acc-1", "INBOX", 1);
        let plain = b"T055 secret body";

        let a = seal(&key, &ctx, plain).unwrap();
        let b = seal(&key, &ctx, plain).unwrap();
        assert_ne!(a, b);
        assert!(!a.windows(plain.len()).any(|w| w == plain));
        assert!(!b.windows(plain.len()).any(|w| w == plain));
    }

    #[test]
    fn the_key_is_created_once_and_kept() {
        let vault = MemoryKeyVault::default();
        let first = load_or_create(&vault).unwrap();
        let ctx = context("acc-1", "INBOX", 7);
        let sealed = seal(&first, &ctx, b"payload").unwrap();

        let second = load_or_create(&vault).unwrap();
        assert_eq!(&*open(&second, &ctx, &sealed).unwrap(), b"payload");

        vault.remove().unwrap();
        let third = load_or_create(&vault).unwrap();
        assert_eq!(open(&third, &ctx, &sealed), Err(MailError::InvalidInput));
    }

    #[test]
    fn a_key_must_be_32_bytes() {
        assert_eq!(
            CacheKey::from_bytes(&[0u8; 31]).err(),
            Some(MailError::Credentials)
        );
        assert_eq!(
            CacheKey::from_bytes(&[0u8; 33]).err(),
            Some(MailError::Credentials)
        );
        assert!(CacheKey::from_bytes(&[0u8; 32]).is_ok());
    }

    #[test]
    fn the_key_target_is_its_own_service() {
        let prefix = format!("{}|", crate::vault::SERVICE);
        assert!(!KEY_TARGET.starts_with(&prefix));
        assert_ne!(crate::vault::target("key").as_deref(), Some(KEY_TARGET));
    }
}
