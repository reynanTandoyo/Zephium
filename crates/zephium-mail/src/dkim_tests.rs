//! Tests for the DKIM check (T-749). Messages are signed here with keys made
//! for these tests; the canonical forms the signer hashes are written out by
//! hand (RFC 6376, 3.4), so the verifier's canonicalization is checked
//! against them rather than against itself.

use super::*;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair, RsaKeyPair, RSA_PKCS1_SHA256};
use std::sync::Mutex;

// A 2048-bit RSA key (PKCS #8) made only for these tests; it signs nothing
// else and is not a secret.
const RSA_TEST_KEY: &str = concat!(
    "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQDNpH84pzRFQQwiYPlIXnM9eGR/tP8SzrpCGrGn7+cs",
    "CrM5a5LDx3ajhjnkaTgKF6bMim8Yv/UQFQ7zzNeDia8biVfXjqSVP8HzXgakBCx4Gi/2CeFxKBdLQDsCAq8uDvJ7m8K7",
    "//rnOoY+L9pPxrtk+pGiy/GUC1M7Rac24dd8hwedCat7N8HXlehQL7XB3yYme8zJt13pGkAF7WH+0gGsSCVATuZBVFLS",
    "skU1kMdu6q7xGtrq22vpViw0e49h5laZjeWP0pjL8ya/yr7vq6qR3dpX5Kn4LXgv7DlGcQe40qFoPe9SkiTQR3ZdW09P",
    "CEnlkcY73AmQZ2cHZ94GKU5lAgMBAAECggEABOrwZOswt5BC6UaO55FkqZ1pr9kk+W7qqt6HDZhR266E0zR0ncx1FJuG",
    "4mS2w50FruIHnpymkGQkh6WIKNvfzWWHLX86hdwwt/BxcbYs1xFvQK/DTaizB+hpENb+F/ihCV4z9bl9J07xu2Z7DsnW",
    "nOdWGMHOTOdJbgMwKMKVW+O2u6I4hs6QWtrxsxalVAuTEWEBpqStvP/tJ4RjYPQ/cvb8Chd6V2qNC90/VwaxjiVgjlHT",
    "uDn74Qyx7HVeuxxX6q//smD7y+hAfKdBLb8RNcWriwFNyx5qF6DtdP32oJC1JOpnV5ECEXxZJsk1N8ybYoLOTx48ie4K",
    "8Hnhbxq0wQKBgQD/1kXuhO3ZasjNXLZUcb0XsJtRsmc3mR7lg2JQVRLE7ssEVtM8tGnT3Kzydk7PEI7YU8e2NWNy5u5c",
    "eAnLmtbdXep0cJyt5APRodyyDh9VSufgo4uwIopz+T13m2k0HdIPu0A+z1la4ADeqDG2KRJHEUTlzV0HjgPaNxt3g9rx",
    "pQKBgQDNxgmAHLNR1eeZSrmL/wIQQ8zLBfHhBpKqhEBbO/WlfYKEqV4wkjOOslk/l1sHtU8v4/L38asU+fsxRJWBi4J2",
    "fe3INDYswFDyjfwgEuDpSuaR1I0diaXsEpSbil/4wu0D6hLXWjTORKgBKi4hYCPMf5NZErsCzINXep0GbLjNwQKBgQD7",
    "Ig8LkBkaryPl0vh39B42Pvp4O7Puc7RMf6fmS1xdTDqlS8WXdVHc0mZCq7e4svxFhhgo2EeC5wVcZ8jVwGziZ+pZ2qEy",
    "YP0OruDBN/Ox+hGcBW59u6pFJYgc/MVMj2lAYAM0pL2F4xV3e4sw0ShL8ru7CNglLlbBwg6IRzqIsQKBgG8hXwwjc+zk",
    "exncs2yaIkEqfLXA1irTY+5XUnJzZW0k5ZJD7iyJKPMN+wlO8sis8MFKeHPTvrOrdi/bfGrkL2dTB1IycHemvZDhgaLI",
    "z1LvMqrbggLLziI6vqtqBf7RNzP//ID1pMMpbRqD7znzNCJDXA6lAP63+M8L1zYbDYuBAoGAJUPt3G9BrZZ2Csc2WfOs",
    "aavksU8h941kNYZpQvyLzgbtpR7Ca4tGH2UfHd5rXz5mtOEqhbiXu93Bm6Jy2gIjcmsylMEYcaO6UXNG1Gvzg5cVWflt",
    "ojZzhN9uATBg62LgilMh0eSgbKZLdsaGjho8PeiFs9nPV1HHJgw2FGkwzSo=",
);

const HEADERS: &str = "From:   Owner  Name   <owner@gmail.com>  \r\n\
To: me@example.org,\r\n  other@example.org\r\n\
Subject: Invitation: Planning\r\n";
const BODY: &str = "Hello  world \r\n\r\n\r\n";
/// HEADERS under relaxed canonicalization, by hand.
const RELAXED_HEADERS: &str = "from:Owner Name <owner@gmail.com>\r\n\
to:me@example.org, other@example.org\r\n\
subject:Invitation: Planning\r\n";
const RELAXED_BODY: &str = "Hello world\r\n";
const SIMPLE_BODY: &str = "Hello  world \r\n";

struct Dns {
    records: Vec<(String, Vec<Vec<u8>>)>,
    asked: Mutex<Vec<String>>,
}

impl Dns {
    fn with(name: &str, record: &str) -> Self {
        Self {
            records: vec![(name.to_owned(), vec![record.as_bytes().to_vec()])],
            asked: Mutex::new(Vec::new()),
        }
    }
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl TxtLookup for Dns {
    fn txt(&self, name: &str) -> Option<Vec<Vec<u8>>> {
        self.asked.lock().unwrap().push(name.to_owned());
        self.records
            .iter()
            .find(|(at, _)| at == name)
            .map(|(_, records)| records.clone())
    }
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn sha(bytes: &[u8]) -> Vec<u8> {
    digest(&SHA256, bytes).as_ref().to_vec()
}

fn der(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let length = content.len();
    if length < 0x80 {
        out.push(u8::try_from(length).unwrap());
    } else if length < 0x100 {
        out.extend([0x81, u8::try_from(length).unwrap()]);
    } else {
        out.push(0x82);
        out.extend_from_slice(&u16::try_from(length).unwrap().to_be_bytes());
    }
    out.extend_from_slice(content);
    out
}

/// A SubjectPublicKeyInfo for an RSAPublicKey, as DKIM records carry it.
fn spki(rsa_public: &[u8]) -> Vec<u8> {
    let algorithm = [
        0x30, 0x0D, 0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x01, 0x05, 0x00,
    ];
    let mut bits = vec![0x00];
    bits.extend_from_slice(rsa_public);
    let mut inner = algorithm.to_vec();
    inner.extend(der(0x03, &bits));
    der(0x30, &inner)
}

fn rsa() -> RsaKeyPair {
    let pkcs8 = base64::engine::general_purpose::STANDARD
        .decode(RSA_TEST_KEY)
        .unwrap();
    RsaKeyPair::from_pkcs8(&pkcs8).unwrap()
}

fn rsa_sign(key: &RsaKeyPair, data: &[u8]) -> Vec<u8> {
    let mut signature = vec![0; key.public().modulus_len()];
    key.sign(
        &RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        data,
        &mut signature,
    )
    .unwrap();
    signature
}

fn rsa_record(key: &RsaKeyPair) -> String {
    format!(
        "v=DKIM1; k=rsa; p={}",
        b64(&spki(key.public_key().as_ref()))
    )
}

struct Spec {
    algorithm: &'static str,
    canon: &'static str,
    domain: &'static str,
    selector: &'static str,
    signed: &'static str,
    extra: Vec<String>,
}

impl Spec {
    fn rsa() -> Self {
        Self {
            algorithm: "rsa-sha256",
            canon: "relaxed",
            domain: "google.com",
            selector: "sel",
            signed: "from:to:subject",
            extra: Vec::new(),
        }
    }
}

/// A message with one DKIM-Signature on top, signed by `sign` over the
/// hand-written canonical data.
fn message(spec: &Spec, sign: &dyn Fn(&[u8]) -> Vec<u8>) -> String {
    let relaxed = spec.canon == "relaxed";
    let body = if relaxed { RELAXED_BODY } else { SIMPLE_BODY };
    let mut parts = vec![
        "v=1".to_owned(),
        format!("a={}", spec.algorithm),
        format!("c={0}/{0}", spec.canon),
        format!("d={}", spec.domain),
        format!("s={}", spec.selector),
        format!("h={}", spec.signed),
        format!("bh={}", b64(&sha(body.as_bytes()))),
    ];
    parts.extend(spec.extra.iter().cloned());
    let data = if relaxed {
        format!("{RELAXED_HEADERS}dkim-signature:{}; b=", parts.join("; "))
    } else {
        format!(
            "{HEADERS}DKIM-Signature: {};\r\n\tb=",
            parts.join(";\r\n\t")
        )
    };
    let signature = b64(&sign(data.as_bytes()));
    let folded = signature
        .as_bytes()
        .chunks(60)
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect::<Vec<_>>()
        .join("\r\n ");
    format!(
        "DKIM-Signature: {};\r\n\tb={folded}\r\n{HEADERS}\r\n{BODY}",
        parts.join(";\r\n\t")
    )
}

fn rsa_message(spec: &Spec, key: &RsaKeyPair) -> String {
    message(spec, &|data| rsa_sign(key, data))
}

#[test]
fn a_relaxed_rsa_signature_of_the_domain_verifies() {
    let key = rsa();
    let dns = Dns::with("sel._domainkey.google.com", &rsa_record(&key));
    let raw = rsa_message(&Spec::rsa(), &key);
    let verified = verify_domain(raw.as_bytes(), "google.com", &dns).unwrap();
    assert_eq!(verified.domain, "google.com");
    assert_eq!(
        verified.values("to").collect::<Vec<_>>(),
        vec!["me@example.org,  other@example.org"]
    );
    assert_eq!(
        verified.values("from").collect::<Vec<_>>(),
        vec!["Owner  Name   <owner@gmail.com>"]
    );
    assert_eq!(
        verified.signed_recipients(),
        vec!["me@example.org", "other@example.org"]
    );
    assert_eq!(dns.asked(), vec!["sel._domainkey.google.com"]);
    // Bare LF line ends (as some stores keep them) verify the same.
    let bare = raw.replace("\r\n", "\n");
    assert!(verify_domain(bare.as_bytes(), "Google.COM.", &dns).is_ok());
}

#[test]
fn a_simple_ed25519_signature_verifies() {
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
    let key = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
    let dns = Dns::with(
        "ed._domainkey.google.com",
        &format!("v=DKIM1; k=ed25519; p={}", b64(key.public_key().as_ref())),
    );
    let spec = Spec {
        algorithm: "ed25519-sha256",
        canon: "simple",
        selector: "ed",
        ..Spec::rsa()
    };
    // RFC 8463: Ed25519 signs the SHA-256 hash of the data.
    let raw = message(&spec, &|data| key.sign(&sha(data)).as_ref().to_vec());
    assert!(verify_domain(raw.as_bytes(), "google.com", &dns).is_ok());
    // Simple canonicalization keeps whitespace: changing it breaks the
    // signature.
    let respaced = raw.replace("Owner  Name", "Owner Name");
    assert_eq!(
        verify_domain(respaced.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Invalid
    );
}

#[test]
fn a_past_expiry_does_not_undo_a_valid_signature() {
    // Google sets x= a week after signing; invitations are read later.
    let key = rsa();
    let dns = Dns::with("sel._domainkey.google.com", &rsa_record(&key));
    let spec = Spec {
        extra: vec!["t=1528637909".into(), "x=1529242709".into()],
        ..Spec::rsa()
    };
    let raw = rsa_message(&spec, &key);
    assert!(verify_domain(raw.as_bytes(), "google.com", &dns).is_ok());
}

#[test]
fn a_raw_rsa_public_key_record_is_read_too() {
    let key = rsa();
    let record = format!("k=rsa; p={}", b64(key.public_key().as_ref()));
    let dns = Dns::with("sel._domainkey.google.com", &record);
    let raw = rsa_message(&Spec::rsa(), &key);
    assert!(verify_domain(raw.as_bytes(), "google.com", &dns).is_ok());
}

#[test]
fn a_changed_body_or_header_does_not_verify() {
    let key = rsa();
    let dns = Dns::with("sel._domainkey.google.com", &rsa_record(&key));
    let raw = rsa_message(&Spec::rsa(), &key);
    let body = raw.replace("Hello  world", "Hello  forged");
    assert_eq!(
        verify_domain(body.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::BodyChanged
    );
    let appended = format!("{raw}BEGIN:VCALENDAR\r\n");
    assert_eq!(
        verify_domain(appended.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::BodyChanged
    );
    let subject = raw.replace("Invitation: Planning", "Invitation: Forged");
    assert_eq!(
        verify_domain(subject.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Invalid
    );
    let to = raw.replace("me@example.org", "victim@example.org");
    assert_eq!(
        verify_domain(to.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Invalid
    );
}

#[test]
fn only_the_signed_instance_of_a_field_is_reported() {
    let key = rsa();
    let dns = Dns::with("sel._domainkey.google.com", &rsa_record(&key));
    let raw = rsa_message(&Spec::rsa(), &key);
    // A From and a To added above the signed ones are not covered: the
    // signature still holds, and only the signed values come back.
    let added = format!("From: boss@group.calendar.google.com\r\nTo: x@example.net\r\n{raw}");
    let verified = verify_domain(added.as_bytes(), "google.com", &dns).unwrap();
    assert_eq!(
        verified.values("from").collect::<Vec<_>>(),
        vec!["Owner  Name   <owner@gmail.com>"]
    );
    assert_eq!(
        verified.values("to").collect::<Vec<_>>(),
        vec!["me@example.org,  other@example.org"]
    );
    // One added below the signed one takes its place in the hash: refused.
    let below = raw.replace(
        "Subject: Invitation: Planning\r\n",
        "Subject: Invitation: Planning\r\nTo: x@example.net\r\n",
    );
    assert_eq!(
        verify_domain(below.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Invalid
    );
}

#[test]
fn another_domain_is_never_looked_up_or_believed() {
    let key = rsa();
    let dns = Dns::with("sel._domainkey.evil.example", &rsa_record(&key));
    let spec = Spec {
        domain: "evil.example",
        ..Spec::rsa()
    };
    let raw = rsa_message(&spec, &key);
    assert_eq!(
        verify_domain(raw.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Unsigned
    );
    assert!(
        dns.asked().is_empty(),
        "no lookup for a domain not asked for"
    );
    // A look-alike is another domain.
    let spec = Spec {
        domain: "google.com.evil.example",
        ..Spec::rsa()
    };
    let raw = rsa_message(&spec, &key);
    assert_eq!(
        verify_domain(raw.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Unsigned
    );
    // Unsigned mail, and mail that only claims a result in a header.
    let forged = format!(
        "Authentication-Results: mx.example.org; dkim=pass header.d=google.com\r\n{HEADERS}\r\n{BODY}"
    );
    assert_eq!(
        verify_domain(forged.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Unsigned
    );
    assert!(dns.asked().is_empty());
}

#[test]
fn malformed_and_unsafe_signatures_are_refused() {
    let key = rsa();
    let dns = Dns::with("sel._domainkey.google.com", &rsa_record(&key));
    let refused = |spec: Spec, failure: Failure| {
        let raw = rsa_message(&spec, &key);
        assert_eq!(
            verify_domain(raw.as_bytes(), "google.com", &dns).unwrap_err(),
            failure,
            "{raw}"
        );
    };
    // A body length limit lets anything be appended.
    refused(
        Spec {
            extra: vec!["l=13".into()],
            ..Spec::rsa()
        },
        Failure::BadSignature,
    );
    // The From field must be signed.
    refused(
        Spec {
            signed: "to:subject",
            ..Spec::rsa()
        },
        Failure::BadSignature,
    );
    // SHA-1 and unknown algorithms are not accepted.
    refused(
        Spec {
            algorithm: "rsa-sha1",
            ..Spec::rsa()
        },
        Failure::BadSignature,
    );
    // A time that is not a number.
    refused(
        Spec {
            extra: vec!["x=soon".into()],
            ..Spec::rsa()
        },
        Failure::BadSignature,
    );
    // An agent outside the signing domain.
    refused(
        Spec {
            extra: vec!["i=@evil.example".into()],
            ..Spec::rsa()
        },
        Failure::BadSignature,
    );
    // A selector that is not a DNS name is never looked up.
    refused(
        Spec {
            selector: "a/../b",
            ..Spec::rsa()
        },
        Failure::BadSignature,
    );
    // Nor one that a lookup tool could read as an option.
    refused(
        Spec {
            selector: "-o",
            ..Spec::rsa()
        },
        Failure::BadSignature,
    );
    assert!(dns
        .asked()
        .iter()
        .all(|name| name == "sel._domainkey.google.com"));

    // Broken base64 in b=, and a cut signature.
    let raw = rsa_message(&Spec::rsa(), &key);
    let broken = raw.replacen("\tb=", "\tb=!!", 1);
    assert_eq!(
        verify_domain(broken.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::BadSignature
    );
    let start = raw.find("\tb=").unwrap() + 3;
    let cut = format!("{}{}", &raw[..start], &raw[start + 8..]);
    assert_eq!(
        verify_domain(cut.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Invalid
    );
    // A repeated tag, and no header/body split at all.
    let repeated = raw.replacen("v=1;", "v=1; v=1;", 1);
    assert_eq!(
        verify_domain(repeated.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Unsigned
    );
    assert_eq!(
        verify_domain(b"no header at all", "google.com", &dns).unwrap_err(),
        Failure::Malformed
    );
}

#[test]
fn unusable_keys_are_no_key() {
    let key = rsa();
    let raw = rsa_message(&Spec::rsa(), &key);
    let public = b64(&spki(key.public_key().as_ref()));
    for record in [
        // Revoked.
        "v=DKIM1; k=rsa; p=".to_owned(),
        // Testing mode counts as unsigned (RFC 6376, 3.6.1).
        format!("v=DKIM1; t=y; k=rsa; p={public}"),
        // The key's kind does not match the signature's algorithm.
        format!("v=DKIM1; k=ed25519; p={public}"),
        // SHA-256 not allowed for this key.
        format!("v=DKIM1; h=sha1; k=rsa; p={public}"),
        // A version that is not first, or not DKIM1.
        format!("k=rsa; v=DKIM1; p={public}"),
        format!("v=DKIM2; k=rsa; p={public}"),
        // Not base64, not a key.
        "v=DKIM1; k=rsa; p=@@@".to_owned(),
        "v=DKIM1; k=rsa; p=AAAA".to_owned(),
    ] {
        let dns = Dns::with("sel._domainkey.google.com", &record);
        assert_eq!(
            verify_domain(raw.as_bytes(), "google.com", &dns).unwrap_err(),
            Failure::NoKey,
            "{record}"
        );
    }
    let nothing = Dns {
        records: Vec::new(),
        asked: Mutex::new(Vec::new()),
    };
    assert_eq!(
        verify_domain(raw.as_bytes(), "google.com", &nothing).unwrap_err(),
        Failure::NoKey
    );
    // Another key than the one that signed.
    let other = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let other = Ed25519KeyPair::from_pkcs8(other.as_ref()).unwrap();
    let spec = Spec {
        algorithm: "ed25519-sha256",
        ..Spec::rsa()
    };
    let raw = message(&spec, &|data| other.sign(&sha(data)).as_ref().to_vec());
    let stranger = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let stranger = Ed25519KeyPair::from_pkcs8(stranger.as_ref()).unwrap();
    let dns = Dns::with(
        "sel._domainkey.google.com",
        &format!("k=ed25519; p={}", b64(stranger.public_key().as_ref())),
    );
    assert_eq!(
        verify_domain(raw.as_bytes(), "google.com", &dns).unwrap_err(),
        Failure::Invalid
    );
}

#[test]
fn canonical_bodies_follow_the_rfc() {
    assert_eq!(simple_body(b""), b"\r\n");
    assert_eq!(simple_body(b"\r\n\r\n"), b"\r\n");
    assert_eq!(simple_body(b"a \r\n\r\n"), b"a \r\n");
    assert_eq!(simple_body(b"a"), b"a\r\n");
    assert_eq!(relaxed_body(b""), b"");
    assert_eq!(relaxed_body(b"\r\n \r\n"), b"");
    assert_eq!(relaxed_body(b" a \t b \r\n\r\nc"), b" a b\r\n\r\nc\r\n");
}

#[test]
fn dig_output_reads_into_records() {
    let output = "\"v=DKIM1; k=rsa; \" \"p=AB\\\"C\\059D\"\n\
                  ;; comment\n\
                  \"second\"\n\
                  \"broken\n\
                  unquoted text\n";
    assert_eq!(
        txt_from_dig(output),
        vec![b"v=DKIM1; k=rsa; p=AB\"C;D".to_vec(), b"second".to_vec()]
    );
    assert!(txt_from_dig("").is_empty());
}

#[test]
fn signers_reports_only_counts_and_the_two_google_domains() {
    let raw = "DKIM-Signature: v=1; a=rsa-sha256; d=google.com; s=a; h=from; bh=AA; b=AA\r\n\
DKIM-Signature: v=1; a=rsa-sha256; d=Gmail.com; s=b; h=from; bh=AA; b=AA\r\n\
DKIM-Signature: v=1; a=rsa-sha256; d=example.org; s=c; h=from; bh=AA; b=AA\r\n\
From: owner@gmail.com\r\n\r\nBody\r\n";
    assert_eq!(signers(raw.as_bytes()), (3, true, true));
    assert_eq!(signers(b"From: a@b.c\r\n\r\nBody\r\n"), (0, false, false));
    assert_eq!(signers(b"no header split"), (0, false, false));
    assert_eq!(Failure::BodyChanged.code(), "body_changed");
}
