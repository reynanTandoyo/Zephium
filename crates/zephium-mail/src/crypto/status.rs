//! Reads GnuPG's machine status lines (`--status-fd`, `[GNUPG:] KEYWORD
//! args`, see GnuPG's `doc/DETAILS`). Only these lines decide outcomes; the
//! human messages around them are never parsed. Pure.

use super::{CryptoProblem, ImportSummary, Protocol, Signature, SignatureState};

/// Longest signer text kept, in characters.
const MAX_SIGNER_CHARS: usize = 256;

/// The status lines in `stderr` (or a status stream), without the prefix.
#[must_use]
pub fn lines(stream: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(stream)
        .lines()
        .filter_map(|line| line.strip_prefix("[GNUPG:] "))
        .map(str::to_owned)
        .collect()
}

fn words(line: &str) -> (&str, Vec<&str>) {
    let mut parts = line.split(' ');
    let keyword = parts.next().unwrap_or("");
    (keyword, parts.collect())
}

/// The gpg-error code of a `FAILURE`/`ERROR` argument (low 16 bits).
fn error_code(text: &str) -> Option<u32> {
    text.parse::<u32>().ok().map(|code| code & 0xffff)
}

const GPG_ERR_BAD_PASSPHRASE: u32 = 11;
const GPG_ERR_NO_SECKEY: u32 = 17;
const GPG_ERR_TIMEOUT: u32 = 62;
const GPG_ERR_CANCELED: u32 = 99;
const GPG_ERR_NO_PUBKEY: u32 = 9;
const GPG_ERR_FULLY_CANCELED: u32 = 198;

/// A problem named by `FAILURE`, `ERROR`, `BAD_PASSPHRASE` or `NO_SECKEY`
/// lines, if any.
#[must_use]
pub fn failure(status: &[String]) -> Option<CryptoProblem> {
    let mut found = None;
    for line in status {
        let (keyword, args) = words(line);
        let problem = match keyword {
            "BAD_PASSPHRASE" | "PINENTRY_CANCELLED" => Some(CryptoProblem::Cancelled),
            "FAILURE" | "ERROR" => match args.get(1).copied().and_then(error_code) {
                Some(GPG_ERR_CANCELED | GPG_ERR_FULLY_CANCELED | GPG_ERR_BAD_PASSPHRASE) => {
                    Some(CryptoProblem::Cancelled)
                }
                Some(GPG_ERR_NO_SECKEY) => Some(CryptoProblem::NoSecretKey),
                Some(GPG_ERR_TIMEOUT) => Some(CryptoProblem::Timeout),
                _ => Some(CryptoProblem::Refused),
            },
            _ => None,
        };
        // The most telling problem wins: a cancelled prompt over the
        // generic failure that follows it.
        if let Some(problem) = problem {
            if found.is_none() || problem == CryptoProblem::Cancelled {
                found = Some(problem);
            }
        }
    }
    found
}

/// Whether decrypting worked, from its status lines.
///
/// # Errors
/// Why it did not.
pub fn decrypted(status: &[String]) -> Result<(), CryptoProblem> {
    let has = |word: &str| status.iter().any(|line| words(line).0 == word);
    if has("DECRYPTION_OKAY") && !has("DECRYPTION_FAILED") {
        return Ok(());
    }
    match failure(status) {
        Some(CryptoProblem::Cancelled) => Err(CryptoProblem::Cancelled),
        _ if has("NO_SECKEY") => Err(CryptoProblem::NoSecretKey),
        Some(CryptoProblem::NoSecretKey) => Err(CryptoProblem::NoSecretKey),
        Some(CryptoProblem::Timeout) => Err(CryptoProblem::Timeout),
        _ if has("NODATA") && !has("BEGIN_DECRYPTION") => Err(CryptoProblem::Malformed),
        _ => Err(CryptoProblem::DecryptFailed),
    }
}

/// The first signature the status lines report, if any.
#[must_use]
pub fn signature(status: &[String]) -> Option<Signature> {
    let mut current: Option<Signature> = None;
    let mut done: Option<Signature> = None;
    for line in status {
        let (keyword, args) = words(line);
        match keyword {
            "NEWSIG" => {
                if current.is_some() {
                    done = done.or(current.take());
                }
                current = Some(blank());
            }
            "GOODSIG" | "EXPSIG" | "EXPKEYSIG" | "REVKEYSIG" | "BADSIG" => {
                let entry = current.get_or_insert_with(blank);
                entry.state = match keyword {
                    "GOODSIG" => SignatureState::Good,
                    "EXPSIG" => SignatureState::Expired,
                    "EXPKEYSIG" => SignatureState::ExpiredKey,
                    "REVKEYSIG" => SignatureState::Revoked,
                    _ => SignatureState::Bad,
                };
                let signer = percent_decoded(&args.get(1..).unwrap_or(&[]).join(" "));
                if !signer.is_empty() {
                    entry.signer = Some(signer);
                }
            }
            "ERRSIG" => {
                let entry = current.get_or_insert_with(blank);
                entry.state = match args.get(5).copied().and_then(error_code) {
                    Some(GPG_ERR_NO_PUBKEY) => SignatureState::UnknownKey,
                    _ => SignatureState::Error,
                };
                // gpg 2.2.7+ names the full fingerprint as the 7th argument.
                if let Some(fpr) = args.get(6).filter(|fpr| super::fingerprint_ok(fpr)) {
                    entry.fingerprint = Some(fpr.to_ascii_uppercase());
                }
            }
            "NO_PUBKEY" => {
                let entry = current.get_or_insert_with(blank);
                if entry.state != SignatureState::Bad {
                    entry.state = SignatureState::UnknownKey;
                }
            }
            "VALIDSIG" => {
                let entry = current.get_or_insert_with(blank);
                // The last argument is the primary key's fingerprint when a
                // subkey signed; otherwise the first is the key itself.
                let primary = args
                    .get(9)
                    .filter(|fpr| super::fingerprint_ok(fpr))
                    .or_else(|| args.first().filter(|fpr| super::fingerprint_ok(fpr)));
                if let Some(fpr) = primary {
                    entry.fingerprint = Some(fpr.to_ascii_uppercase());
                }
                entry.created = args.get(2).and_then(|time| timestamp(time));
            }
            "TRUST_FULLY" | "TRUST_ULTIMATE" => {
                current.get_or_insert_with(blank).trusted = true;
            }
            "TRUST_UNDEFINED" | "TRUST_NEVER" | "TRUST_MARGINAL" => {
                current.get_or_insert_with(blank).trusted = false;
            }
            _ => {}
        }
    }
    let found = done.or(current)?;
    // A record with no verdict at all is not a signature.
    (found.state != SignatureState::Error || found.fingerprint.is_some()).then_some(found)
}

fn blank() -> Signature {
    Signature {
        state: SignatureState::Error,
        fingerprint: None,
        signer: None,
        signer_emails: Vec::new(),
        trusted: false,
        matches_sender: false,
        created: None,
    }
}

/// Seconds since the epoch, or `gpgsm`'s ISO 8601 basic form.
fn timestamp(text: &str) -> Option<i64> {
    super::colons::date(text)
}

/// Undoes `%XX` escapes in a status argument and drops control characters.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if let Some(value) = text
                .get(index + 1..index + 3)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out)
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_SIGNER_CHARS)
        .collect()
}

/// The `micalg` for a signature that was just made, from `SIG_CREATED`.
#[must_use]
pub fn micalg(status: &[String], protocol: Protocol) -> Option<String> {
    let hash = status.iter().find_map(|line| {
        let (keyword, args) = words(line);
        (keyword == "SIG_CREATED")
            .then(|| args.get(2).and_then(|code| code.parse::<u32>().ok()))
            .flatten()
    })?;
    let name = match hash {
        2 => "sha1",
        8 => "sha256",
        9 => "sha384",
        10 => "sha512",
        11 => "sha224",
        _ => return None,
    };
    Some(match protocol {
        Protocol::OpenPgp => format!("pgp-{name}"),
        // RFC 8551 spells them sha-1, sha-256 and so on.
        Protocol::Smime => format!("sha-{}", &name[3..]),
    })
}

/// The counts of an import, from `IMPORT_RES`.
#[must_use]
pub fn import_summary(status: &[String]) -> Option<ImportSummary> {
    status.iter().find_map(|line| {
        let (keyword, args) = words(line);
        if keyword != "IMPORT_RES" {
            return None;
        }
        let number = |index: usize| {
            args.get(index)
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(0)
        };
        Some(ImportSummary {
            considered: number(0),
            imported: number(2),
            unchanged: number(4),
            secret: number(9),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(text: &str) -> Vec<String> {
        lines(text.as_bytes())
    }

    #[test]
    fn a_good_trusted_signature_inside_an_encryption_reads() {
        let lines = status(
            "[GNUPG:] ENC_TO B7DDD3D43862EC1F 18 0\n\
             [GNUPG:] DECRYPTION_KEY FE94 5E27 u\n\
             [GNUPG:] BEGIN_DECRYPTION\n\
             [GNUPG:] NEWSIG\n\
             [GNUPG:] GOODSIG CDC5A23633A0850D Test A <a@example.org>\n\
             [GNUPG:] VALIDSIG 5E274A912BBD8645BAE96B33CDC5A23633A0850D 2026-12-11 1796965093 0 4 0 22 10 00 5E274A912BBD8645BAE96B33CDC5A23633A0850D\n\
             [GNUPG:] TRUST_ULTIMATE 0 pgp\n\
             [GNUPG:] DECRYPTION_OKAY\n\
             [GNUPG:] GOODMDC\n",
        );
        assert_eq!(decrypted(&lines), Ok(()));
        let signature = signature(&lines).unwrap();
        assert_eq!(signature.state, SignatureState::Good);
        assert_eq!(
            signature.fingerprint.as_deref(),
            Some("5E274A912BBD8645BAE96B33CDC5A23633A0850D")
        );
        assert_eq!(signature.signer.as_deref(), Some("Test A <a@example.org>"));
        assert!(signature.trusted);
        assert_eq!(signature.created, Some(1_796_965_093));
    }

    #[test]
    fn failures_are_told_apart() {
        let no_key = status(
            "[GNUPG:] ENC_TO 1111 1 0\n[GNUPG:] NO_SECKEY 1111\n[GNUPG:] BEGIN_DECRYPTION\n[GNUPG:] DECRYPTION_FAILED\n[GNUPG:] END_DECRYPTION\n",
        );
        assert_eq!(decrypted(&no_key), Err(CryptoProblem::NoSecretKey));
        let cancelled = status(
            "[GNUPG:] BEGIN_DECRYPTION\n[GNUPG:] PINENTRY_LAUNCHED 1 curses\n[GNUPG:] FAILURE decrypt 83886179\n",
        );
        assert_eq!(decrypted(&cancelled), Err(CryptoProblem::Cancelled));
        let junk = status("[GNUPG:] NODATA 2\n[GNUPG:] FAILURE decrypt 4294967295\n");
        assert_eq!(decrypted(&junk), Err(CryptoProblem::Malformed));
        assert_eq!(decrypted(&[]), Err(CryptoProblem::DecryptFailed));
        // A forged success line after a failure does not count.
        let both = status("[GNUPG:] DECRYPTION_FAILED\n[GNUPG:] DECRYPTION_OKAY\n");
        assert!(decrypted(&both).is_err());
    }

    #[test]
    fn signature_verdicts_are_read() {
        let unknown = status(
            "[GNUPG:] NEWSIG\n[GNUPG:] ERRSIG 1111111111111111 1 8 00 1796965093 9 AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n[GNUPG:] NO_PUBKEY 1111111111111111\n",
        );
        let signature = signature(&unknown).unwrap();
        assert_eq!(signature.state, SignatureState::UnknownKey);
        assert_eq!(signature.fingerprint.as_deref(), Some(&*"A".repeat(40)));
        let bad = status("[GNUPG:] NEWSIG\n[GNUPG:] BADSIG 1111 Mallory %3Cm@x.org%3E\n");
        let signature = super::signature(&bad).unwrap();
        assert_eq!(signature.state, SignatureState::Bad);
        assert_eq!(signature.signer.as_deref(), Some("Mallory <m@x.org>"));
        assert!(!signature.trusted);
        let smime = status(
            "[GNUPG:] NEWSIG\n[GNUPG:] GOODSIG 070F9B895A40346020C7AA1CAFDE34C7108B14F7 /CN=Test B\n[GNUPG:] VALIDSIG 070F9B895A40346020C7AA1CAFDE34C7108B14F7 2026-12-11 20261211T045836 20630405T170000 0 0 1 8 00\n[GNUPG:] TRUST_FULLY 0 shell\n",
        );
        let signature = super::signature(&smime).unwrap();
        assert_eq!(signature.created, Some(1_796_965_116));
        assert!(signature.trusted);
        assert!(super::signature(&status("[GNUPG:] PLAINTEXT 62 0\n")).is_none());
    }

    #[test]
    fn micalg_and_import_counts_are_read() {
        let made = status("[GNUPG:] SIG_CREATED D 22 10 00 1796965093 5E27\n");
        assert_eq!(
            micalg(&made, Protocol::OpenPgp).as_deref(),
            Some("pgp-sha512")
        );
        assert_eq!(micalg(&made, Protocol::Smime).as_deref(), Some("sha-512"));
        let odd = status("[GNUPG:] SIG_CREATED D 22 1 00 1 5E27\n");
        assert_eq!(micalg(&odd, Protocol::OpenPgp), None);
        let import = status("[GNUPG:] IMPORT_RES 3 0 2 0 1 0 0 0 0 1 1 0 0 0 0\n");
        assert_eq!(
            import_summary(&import),
            Some(ImportSummary {
                considered: 3,
                imported: 2,
                unchanged: 1,
                secret: 1
            })
        );
    }
}
