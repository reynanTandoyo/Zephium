//! Reads GnuPG's `--with-colons` key listings (`gpg` and `gpgsm` share the
//! format; see GnuPG's `doc/DETAILS`). Pure and bounded: the text comes from
//! a local tool, but it names keys other people made.

use super::{Key, KeyState, Protocol, Validity, MAX_KEYS};

/// Most user IDs kept per key.
const MAX_USER_IDS: usize = 20;
/// Longest user ID kept, in characters.
const MAX_USER_ID_CHARS: usize = 256;

/// Parses a listing into keys, in the listing's order. `secret` marks every
/// key as having a secret part (a `--list-secret-keys` listing).
#[must_use]
pub fn parse_keys(protocol: Protocol, listing: &str, secret: bool) -> Vec<Key> {
    let mut keys: Vec<Key> = Vec::new();
    // The fingerprint line after a primary record belongs to it; the ones
    // after subkey records do not.
    let mut want_primary_fpr = false;
    for line in listing.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        let Some(&kind) = fields.first() else {
            continue;
        };
        match kind {
            "pub" | "sec" | "crt" | "crs" => {
                if keys.len() >= MAX_KEYS {
                    break;
                }
                let capabilities = field(&fields, 12);
                let validity_code = field(&fields, 2);
                keys.push(Key {
                    protocol,
                    fingerprint: String::new(),
                    user_ids: Vec::new(),
                    emails: Vec::new(),
                    secret: secret || kind == "sec" || kind == "crs",
                    can_encrypt: capabilities.contains('E'),
                    can_sign: capabilities.contains('S'),
                    state: state_of(validity_code, capabilities),
                    validity: validity_of(validity_code),
                    created: date(field(&fields, 6)),
                    expires: date(field(&fields, 7)),
                });
                want_primary_fpr = true;
            }
            "sub" | "ssb" => want_primary_fpr = false,
            "fpr" if want_primary_fpr => {
                want_primary_fpr = false;
                if let Some(key) = keys.last_mut() {
                    let fingerprint = field(&fields, 10).to_ascii_uppercase();
                    if super::fingerprint_ok(&fingerprint) {
                        key.fingerprint = fingerprint;
                    }
                }
            }
            "uid" => {
                let Some(key) = keys.last_mut() else {
                    continue;
                };
                // A revoked or expired user ID does not name the key's owner.
                if matches!(field(&fields, 2), "r" | "e" | "i") {
                    continue;
                }
                let user_id: String = unescape(field(&fields, 10))
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_USER_ID_CHARS)
                    .collect();
                if user_id.is_empty() || key.user_ids.len() >= MAX_USER_IDS {
                    continue;
                }
                for email in emails_in(&user_id) {
                    if !key.emails.contains(&email) {
                        key.emails.push(email);
                    }
                }
                key.user_ids.push(user_id);
            }
            _ => {}
        }
    }
    keys.retain(|key| !key.fingerprint.is_empty());
    keys
}

fn field<'a>(fields: &[&'a str], number: usize) -> &'a str {
    fields.get(number - 1).copied().unwrap_or("")
}

fn validity_of(code: &str) -> Validity {
    match code {
        "u" => Validity::Ultimate,
        "f" => Validity::Full,
        "m" => Validity::Marginal,
        "n" => Validity::Never,
        _ => Validity::Unknown,
    }
}

fn state_of(validity: &str, capabilities: &str) -> KeyState {
    if capabilities.contains('D') || validity == "d" {
        return KeyState::Disabled;
    }
    match validity {
        "e" => KeyState::Expired,
        "r" => KeyState::Revoked,
        "i" => KeyState::Invalid,
        _ => KeyState::Valid,
    }
}

/// A date field: seconds since the epoch, or (in `gpgsm`) ISO 8601 basic
/// `YYYYMMDDTHHMMSS`. Empty means none.
pub(crate) fn date(text: &str) -> Option<i64> {
    if text.is_empty() {
        return None;
    }
    if text.bytes().all(|b| b.is_ascii_digit()) {
        return text.parse().ok().filter(|seconds| *seconds > 0);
    }
    let bytes = text.as_bytes();
    if bytes.len() != 15 || bytes[8] != b'T' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (year, month, day) = (number(0..4)?, number(4..6)?, number(6..8)?);
    let (hour, minute, second) = (number(9..11)?, number(11..13)?, number(13..15)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's
/// algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Undoes the listing's `\xNN` escapes (a colon is `\x3a`). The bytes are
/// UTF-8; anything else is replaced.
fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' && bytes.get(index + 1) == Some(&b'x') {
            if let Some(value) = text
                .get(index + 2..index + 4)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            {
                out.push(value);
                index += 4;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The addresses a user ID names: the part in angle brackets, or the whole
/// ID when it is a bare address. Lower-case.
#[must_use]
pub fn emails_in(user_id: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = user_id;
    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('>') else {
            break;
        };
        push_email(&mut found, &after[..end]);
        rest = &after[end + 1..];
    }
    if found.is_empty() {
        push_email(&mut found, user_id.trim());
    }
    found
}

fn push_email(found: &mut Vec<String>, candidate: &str) {
    let candidate = candidate.trim();
    let Some((local, domain)) = candidate.rsplit_once('@') else {
        return;
    };
    if local.is_empty()
        || domain.is_empty()
        || !domain.contains('.')
        || candidate.len() > 254
        || candidate
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>,;\"".contains(c))
    {
        return;
    }
    let email = candidate.to_lowercase();
    if !found.contains(&email) {
        found.push(email);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GPG: &str = "\
tru::1:1796965093:0:3:1:5
pub:u:255:22:CDC5A23633A0850D:1796965093:::u:::scESC:::+:::ed25519:::0:
fpr:::::::::5E274A912BBD8645BAE96B33CDC5A23633A0850D:
grp:::::::::2F1A:
uid:u::::1796965093::ABC::Test A <A@Example.org>::::::::::0:
uid:r::::1796965093::DEF::Old \\x3a Name <old@example.org>::::::::::0:
sub:u:255:18:B7DDD3D43862EC1F:1796965093::::::e:::+:::cv25519::
fpr:::::::::FE94013A19FA84BE141304E5B7DDD3D43862EC1F:
pub:e:2048:1:1111111111111111:1500000000:1600000000::-:::sc:::::::
fpr:::::::::AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA:
uid:e::::1500000000::GHI::Gone <gone@example.org>::::::::::0:
";

    #[test]
    fn a_gpg_listing_reads_into_keys() {
        let keys = parse_keys(Protocol::OpenPgp, GPG, false);
        assert_eq!(keys.len(), 2);
        let first = &keys[0];
        assert_eq!(
            first.fingerprint,
            "5E274A912BBD8645BAE96B33CDC5A23633A0850D"
        );
        assert_eq!(first.user_ids, vec!["Test A <A@Example.org>"]);
        assert_eq!(first.emails, vec!["a@example.org"]);
        assert!(first.can_encrypt && first.can_sign && !first.secret);
        assert_eq!(
            (first.state, first.validity),
            (KeyState::Valid, Validity::Ultimate)
        );
        assert_eq!(first.created, Some(1_796_965_093));
        assert_eq!(first.expires, None);
        let second = &keys[1];
        assert_eq!(second.state, KeyState::Expired);
        assert!(!second.can_encrypt, "no usable encryption capability");
        assert!(second.emails.is_empty(), "an expired user ID names nobody");
    }

    /// Git for Windows' gpg 2.4.5 (keyboxd) for a key made with a one-day
    /// expiry: ed25519 [SC] and a cv25519 [E] subkey that expire too (T-764).
    const EXPIRING_SECRET: &str = "\
sec:u:255:22:0E01DB0EEC3A2787:1797026254:1797112654::u:::scESC:::+::ed25519:::0:
fpr:::::::::E2F0630FAA2A2A7F715D3C7D0E01DB0EEC3A2787:
grp:::::::::5D1F272873738D00FC97C98416BE77BF291E0AA7:
uid:u::::1797026254::CFF27A90603A6445ECFED2862F11EB9926979160::QA Test <QA@example.org>::::::::::0:
ssb:u:255:18:06B3A2682881C344:1797026254:1797112654:::::e:::+::cv25519::
fpr:::::::::267F1CD22F11AD44B4510B2206B3A2682881C344:
grp:::::::::305FEF0F78FE9E5DEF8DEB68F9119D509193D159:
";
    const EXPIRING_PUBLIC: &str = "\
tru::1:1797026076:1797112476:3:1:5
pub:u:255:22:0E01DB0EEC3A2787:1797026254:1797112654::u:::scESC:::::ed25519:::0:
fpr:::::::::E2F0630FAA2A2A7F715D3C7D0E01DB0EEC3A2787:
uid:u::::1797026254::CFF27A90603A6445ECFED2862F11EB9926979160::QA Test <QA@example.org>::::::::::0:
sub:u:255:18:06B3A2682881C344:1797026254:1797112654:::::e:::::cv25519::
fpr:::::::::267F1CD22F11AD44B4510B2206B3A2682881C344:
";

    #[test]
    fn a_key_with_an_expiry_is_valid_and_usable_until_then() {
        for (listing, secret) in [(EXPIRING_SECRET, true), (EXPIRING_PUBLIC, false)] {
            let keys = parse_keys(Protocol::OpenPgp, listing, false);
            assert_eq!(keys.len(), 1, "{listing}");
            let key = &keys[0];
            assert_eq!(
                key.fingerprint, "E2F0630FAA2A2A7F715D3C7D0E01DB0EEC3A2787",
                "the primary's fingerprint, not the subkey's"
            );
            assert_eq!(key.secret, secret);
            assert_eq!(key.emails, vec!["qa@example.org"]);
            assert_eq!(
                (key.state, key.validity),
                (KeyState::Valid, Validity::Ultimate)
            );
            assert!(key.can_encrypt && key.can_sign);
            assert_eq!(key.created, Some(1_797_026_254));
            assert_eq!(key.expires, Some(1_797_112_654));
        }
        // Planned as the sender's own key for a signed and encrypted
        // message to themselves, and for an encrypted draft (T-751).
        let public = parse_keys(Protocol::OpenPgp, EXPIRING_PUBLIC, false);
        let secret = parse_keys(Protocol::OpenPgp, EXPIRING_SECRET, true);
        for sign in [true, false] {
            let plan = super::super::keys::plan(
                super::super::Protection {
                    protocol: Protocol::OpenPgp,
                    sign,
                    encrypt: true,
                },
                &public,
                &secret,
                &["qa@example.org".into()],
                &["qa@example.org".into()],
                &[],
                &std::collections::HashSet::new(),
            );
            assert!(plan.complete(), "{plan:?}");
            assert_eq!(plan.recipients.len(), 1);
            assert_eq!(plan.signer.is_some(), sign);
        }
    }

    #[test]
    fn a_gpgsm_listing_reads_iso_dates_and_alt_names() {
        let listing = "\
crs::2048:1:AFDE34C7108B14F7:20261211T045836:20630405T170000:446AD2:::/CN=Test B:/CN=Test B::escaESCA::::::::
fpr:::::::::070F9B895A40346020C7AA1CAFDE34C7108B14F7:
grp:::::::::DF3F:
uid:::::::::/CN=Test B:
uid:::::::::<b@example.org>:
";
        let keys = parse_keys(Protocol::Smime, listing, false);
        assert_eq!(keys.len(), 1);
        assert!(keys[0].secret);
        assert_eq!(keys[0].emails, vec!["b@example.org"]);
        assert_eq!(keys[0].created, Some(1_796_965_116));
        assert!(keys[0].expires.is_some_and(|at| at > 2_900_000_000));
    }

    #[test]
    fn escapes_and_junk_are_handled() {
        assert_eq!(unescape("a\\x3ab\\x"), "a:b\\x");
        assert_eq!(
            emails_in("Name <x@y.org>, <z@w.net>"),
            vec!["x@y.org", "z@w.net"]
        );
        assert_eq!(emails_in("plain@host.org"), vec!["plain@host.org"]);
        assert!(emails_in("no address").is_empty());
        assert!(emails_in("<bad address@x.org>").is_empty());
        assert!(parse_keys(
            Protocol::OpenPgp,
            "pub:u\nuid:::\nfpr:::::::::nothex:",
            false
        )
        .is_empty());
        assert_eq!(date("20261211T045836"), Some(1_796_965_116));
        assert_eq!(date("2026121T00000"), None);
        assert_eq!(date("20261311T000000"), None);
    }
}
