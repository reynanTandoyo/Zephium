//! Fork (T-749, DEC-078): checks a DKIM signature (RFC 6376, RFC 8463) of one
//! named domain on a raw message. Only what Mail needs to believe that a
//! message came from that domain's mail system: `rsa-sha256` and
//! `ed25519-sha256`, simple and relaxed canonicalization, the whole body (a
//! signature with `l=` covers only part of it and is refused), keys read from
//! DNS through [`TxtLookup`]. An `Authentication-Results` header is never
//! read: anyone on the way may have written one.
//!
//! The message is hostile input: every size is bounded, and a key is looked
//! up only for the domain the caller names, so a message can never make Mail
//! query a server of the sender's choosing.

use base64::Engine as _;
use ring::digest::{digest, SHA256};
use ring::signature::{self, UnparsedPublicKey};

use crate::limits::MAX_MESSAGE_BYTES;

/// Signatures of the named domain checked per message.
const MAX_SIGNATURES: usize = 8;
/// Header fields read per message.
const MAX_FIELDS: usize = 1_000;
/// Names one signature may list in `h=`.
const MAX_SIGNED_NAMES: usize = 64;
/// Bytes of one DKIM-Signature field.
const MAX_SIGNATURE_FIELD_BYTES: usize = 8 * 1024;
/// Bytes of one key record (all its strings together).
const MAX_KEY_RECORD_BYTES: usize = 8 * 1024;
/// Key records considered per lookup.
const MAX_KEY_RECORDS: usize = 8;

/// Reads the TXT records of one DNS name. Each record is the concatenation of
/// its strings. `None` when the lookup failed or found nothing.
pub trait TxtLookup: Send + Sync {
    /// The TXT records at `name` (a checked, lower-case DNS name).
    fn txt(&self, name: &str) -> Option<Vec<Vec<u8>>>;
}

/// A signature that verified.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Verified {
    /// The signing domain (`d=`), lower-case.
    pub domain: String,
    /// The header fields the signature covers, as (lower-case name, unfolded
    /// value), in the order they were signed. Only these may be believed.
    pub signed: Vec<(String, String)>,
}

impl Verified {
    /// The unfolded values of the signed fields called `name`.
    pub fn values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.signed
            .iter()
            .filter(move |(field, _)| field.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The addresses in the signed To and Cc fields, lower-case, each once.
    #[must_use]
    pub fn signed_recipients(&self) -> Vec<String> {
        let mut block = String::new();
        for (name, value) in &self.signed {
            if name == "to" || name == "cc" {
                block.push_str(name);
                block.push_str(": ");
                block.push_str(value);
                block.push_str("\r\n");
            }
        }
        if block.is_empty() {
            return Vec::new();
        }
        block.push_str("\r\n");
        let Some(message) = mail_parser::MessageParser::default().parse(block.as_bytes()) else {
            return Vec::new();
        };
        let mut found: Vec<String> = Vec::new();
        for list in [message.to(), message.cc()].into_iter().flatten() {
            for address in list.iter() {
                let Some(email) = address.address() else {
                    continue;
                };
                let email = email.trim().to_lowercase();
                if !email.is_empty()
                    && email.len() <= 320
                    && found.len() < crate::limits::MAX_ADDRESSES
                    && !found.contains(&email)
                {
                    found.push(email);
                }
            }
        }
        found
    }
}

/// Why no signature of the domain verified, for closed diagnostics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    /// The message is too large or has no header/body split.
    Malformed,
    /// No DKIM-Signature of the domain was found.
    Unsigned,
    /// A signature of the domain was found but its tags are not usable
    /// (unknown algorithm, `l=`, missing `from`, bad encoding).
    BadSignature,
    /// The key could not be found, or is revoked, testing-only or unusable.
    NoKey,
    /// The body is not the body that was signed.
    BodyChanged,
    /// The signature does not match the signed header fields.
    Invalid,
}

/// The first signature by `domain` on `raw` that verifies.
///
/// An expiry (`x=`) is not enforced, as RFC 6376 allows: Google sets it
/// about a week after signing, and an invitation is often opened later.
/// Replay is bounded by the caller instead (the signed recipients).
///
/// # Errors
/// The most telling reason none did.
pub fn verify_domain(
    raw: &[u8],
    domain: &str,
    lookup: &dyn TxtLookup,
) -> Result<Verified, Failure> {
    if raw.len() > MAX_MESSAGE_BYTES {
        return Err(Failure::Malformed);
    }
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    if !dns_name_ok(&domain) {
        return Err(Failure::Malformed);
    }
    let message = crlf(raw);
    let (fields, body) = split(&message).ok_or(Failure::Malformed)?;
    let mut worst = Failure::Unsigned;
    let mut seen = 0;
    for field in fields.iter().filter(|field| field.is("dkim-signature")) {
        if seen >= MAX_SIGNATURES {
            break;
        }
        let Some(tags) = Tags::read(field) else {
            continue;
        };
        if !tags
            .domain()
            .is_some_and(|d| d.eq_ignore_ascii_case(&domain))
        {
            continue;
        }
        seen += 1;
        match check(field, &tags, &fields, body, &domain, lookup) {
            Ok(verified) => return Ok(verified),
            Err(failure) => worst = rank(worst, failure),
        }
    }
    Err(worst)
}

/// Keeps the reason that got furthest into the check.
impl Failure {
    /// A closed name for diagnostics.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::Unsigned => "unsigned",
            Self::BadSignature => "bad_signature",
            Self::NoKey => "no_key",
            Self::BodyChanged => "body_changed",
            Self::Invalid => "invalid",
        }
    }
}

/// Who signed `raw`, for closed diagnostics: how many DKIM signatures it
/// carries (at most [`MAX_SIGNATURES`] are read) and whether `google.com` and
/// `gmail.com` are among their domains. No other domain is reported.
#[must_use]
pub fn signers(raw: &[u8]) -> (usize, bool, bool) {
    if raw.len() > MAX_MESSAGE_BYTES {
        return (0, false, false);
    }
    let message = crlf(raw);
    let Some((fields, _)) = split(&message) else {
        return (0, false, false);
    };
    let mut count = 0;
    let (mut google, mut gmail) = (false, false);
    for field in fields
        .iter()
        .filter(|field| field.is("dkim-signature"))
        .take(MAX_SIGNATURES)
    {
        count += 1;
        if let Some(tags) = Tags::read(field) {
            let domain = tags.domain().unwrap_or_default();
            google |= domain.eq_ignore_ascii_case("google.com");
            gmail |= domain.eq_ignore_ascii_case("gmail.com");
        }
    }
    (count, google, gmail)
}

fn rank(a: Failure, b: Failure) -> Failure {
    let level = |failure: Failure| match failure {
        Failure::Unsigned => 0,
        Failure::Malformed => 1,
        Failure::BadSignature => 2,
        Failure::NoKey => 3,
        Failure::BodyChanged => 4,
        Failure::Invalid => 5,
    };
    if level(b) > level(a) {
        b
    } else {
        a
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Algorithm {
    RsaSha256,
    Ed25519Sha256,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Canon {
    Simple,
    Relaxed,
}

fn check(
    field: &Field<'_>,
    tags: &Tags,
    fields: &[Field<'_>],
    body: &[u8],
    domain: &str,
    lookup: &dyn TxtLookup,
) -> Result<Verified, Failure> {
    let bad = Failure::BadSignature;
    if tags.get("v") != Some("1") || tags.get("l").is_some() {
        return Err(bad);
    }
    let algorithm = match tags.get("a").map(str::to_ascii_lowercase).as_deref() {
        Some("rsa-sha256") => Algorithm::RsaSha256,
        Some("ed25519-sha256") => Algorithm::Ed25519Sha256,
        _ => return Err(bad),
    };
    let (header_canon, body_canon) = canonicalization(tags.get("c")).ok_or(bad)?;
    if let Some(query) = tags.get("q") {
        if !query
            .split(':')
            .any(|method| method.trim().eq_ignore_ascii_case("dns/txt"))
        {
            return Err(bad);
        }
    }
    let selector = tags.get("s").map(str::to_ascii_lowercase).ok_or(bad)?;
    if !dns_name_ok(&selector) {
        return Err(bad);
    }
    // The agent (i=), when named, belongs to the signing domain.
    if let Some(agent) = tags.get("i") {
        let agent_domain = agent.rsplit_once('@').map_or(agent, |(_, d)| d);
        let agent_domain = agent_domain.to_ascii_lowercase();
        if agent_domain != domain && !agent_domain.ends_with(&format!(".{domain}")) {
            return Err(bad);
        }
    }
    // Times, when given, are numbers; they are not enforced (see
    // `verify_domain`).
    for tag in ["t", "x"] {
        if let Some(time) = tags.get(tag) {
            time.parse::<u64>().map_err(|_| bad)?;
        }
    }
    let names: Vec<String> = tags
        .get("h")
        .ok_or(bad)?
        .split(':')
        .map(|name| name.trim().to_ascii_lowercase())
        .collect();
    if names.is_empty()
        || names.len() > MAX_SIGNED_NAMES
        || names.iter().any(|name| name.is_empty())
        || !names.iter().any(|name| name == "from")
    {
        return Err(bad);
    }
    let body_hash = base64(tags.get("bh").ok_or(bad)?).ok_or(bad)?;
    let signature_bytes = base64(tags.get("b").ok_or(bad)?).ok_or(bad)?;
    if signature_bytes.is_empty() {
        return Err(bad);
    }

    let key = key(lookup, &selector, domain, algorithm, tags.get("i"))?;

    let canonical_body = match body_canon {
        Canon::Simple => simple_body(body),
        Canon::Relaxed => relaxed_body(body),
    };
    if digest(&SHA256, &canonical_body).as_ref() != body_hash.as_slice() {
        return Err(Failure::BodyChanged);
    }

    // The signed fields: for each listed name, the last instance not yet
    // used, from the bottom up. A name with no instance left adds nothing.
    let mut used = vec![false; fields.len()];
    let mut data = Vec::new();
    let mut signed = Vec::new();
    for name in &names {
        let found = (0..fields.len())
            .rev()
            .find(|&at| !used[at] && fields[at].is(name));
        if let Some(at) = found {
            used[at] = true;
            data.extend_from_slice(&canonical_field(fields[at].raw, header_canon));
            signed.push((name.clone(), unfolded_value(fields[at].raw)));
        }
    }
    if !signed.iter().any(|(name, _)| name == "from") {
        return Err(Failure::Invalid);
    }
    let own = canonical_field(&without_b_value(field.raw), header_canon);
    data.extend_from_slice(own.strip_suffix(b"\r\n").unwrap_or(own.as_slice()));

    let ok = match (algorithm, &key) {
        (Algorithm::RsaSha256, Key::Rsa(der)) => {
            UnparsedPublicKey::new(&signature::RSA_PKCS1_2048_8192_SHA256, der)
                .verify(&data, &signature_bytes)
                .is_ok()
        }
        (Algorithm::Ed25519Sha256, Key::Ed25519(raw_key)) => {
            // RFC 8463: Ed25519 signs the SHA-256 hash of the data.
            let hash = digest(&SHA256, &data);
            UnparsedPublicKey::new(&signature::ED25519, raw_key)
                .verify(hash.as_ref(), &signature_bytes)
                .is_ok()
        }
        _ => false,
    };
    if ok {
        Ok(Verified {
            domain: domain.to_owned(),
            signed,
        })
    } else {
        Err(Failure::Invalid)
    }
}

fn canonicalization(value: Option<&str>) -> Option<(Canon, Canon)> {
    let one = |text: &str| match text.trim().to_ascii_lowercase().as_str() {
        "simple" => Some(Canon::Simple),
        "relaxed" => Some(Canon::Relaxed),
        _ => None,
    };
    match value {
        None => Some((Canon::Simple, Canon::Simple)),
        Some(text) => match text.split_once('/') {
            Some((header, body)) => Some((one(header)?, one(body)?)),
            None => Some((one(text)?, Canon::Simple)),
        },
    }
}

enum Key {
    /// A PKCS #1 RSAPublicKey (DER).
    Rsa(Vec<u8>),
    /// A raw 32-byte Ed25519 key.
    Ed25519(Vec<u8>),
}

fn key(
    lookup: &dyn TxtLookup,
    selector: &str,
    domain: &str,
    algorithm: Algorithm,
    agent: Option<&str>,
) -> Result<Key, Failure> {
    let name = format!("{selector}._domainkey.{domain}");
    if !dns_name_ok(&name) {
        return Err(Failure::BadSignature);
    }
    let records = lookup.txt(&name).ok_or(Failure::NoKey)?;
    for record in records.iter().take(MAX_KEY_RECORDS) {
        if record.len() > MAX_KEY_RECORD_BYTES {
            continue;
        }
        let Ok(text) = std::str::from_utf8(record) else {
            continue;
        };
        if let Some(key) = parse_key(text, domain, algorithm, agent) {
            return Ok(key);
        }
    }
    Err(Failure::NoKey)
}

fn parse_key(text: &str, domain: &str, algorithm: Algorithm, agent: Option<&str>) -> Option<Key> {
    let tags = tag_list(text)?;
    let get = |name: &str| {
        tags.iter()
            .find(|(tag, _)| tag == name)
            .map(|(_, value)| value.as_str())
    };
    if let Some(version) = get("v") {
        // When present, v= comes first.
        if version != "DKIM1" || tags.first().is_none_or(|(tag, _)| tag != "v") {
            return None;
        }
    }
    if let Some(hashes) = get("h") {
        if !hashes
            .split(':')
            .any(|hash| hash.trim().eq_ignore_ascii_case("sha256"))
        {
            return None;
        }
    }
    if let Some(flags) = get("t") {
        let flags: Vec<String> = flags
            .split(':')
            .map(|flag| flag.trim().to_ascii_lowercase())
            .collect();
        // A key in testing mode must not be treated differently from no
        // signature at all (RFC 6376, 3.6.1).
        if flags.iter().any(|flag| flag == "y") {
            return None;
        }
        if flags.iter().any(|flag| flag == "s") {
            if let Some(agent) = agent {
                let agent_domain = agent.rsplit_once('@').map_or(agent, |(_, d)| d);
                if !agent_domain.eq_ignore_ascii_case(domain) {
                    return None;
                }
            }
        }
    }
    let kind = get("k").unwrap_or("rsa").to_ascii_lowercase();
    // An empty p= is a revoked key.
    let bytes = base64(get("p")?)?;
    if bytes.is_empty() {
        return None;
    }
    match (kind.as_str(), algorithm) {
        ("rsa", Algorithm::RsaSha256) => Some(Key::Rsa(rsa_public_key(&bytes)?.to_vec())),
        ("ed25519", Algorithm::Ed25519Sha256) if bytes.len() == 32 => Some(Key::Ed25519(bytes)),
        _ => None,
    }
}

/// The RSAPublicKey inside a SubjectPublicKeyInfo for rsaEncryption, or the
/// bytes themselves when they already are an RSAPublicKey (a SEQUENCE that
/// starts with an INTEGER).
fn rsa_public_key(der: &[u8]) -> Option<&[u8]> {
    const RSA_ENCRYPTION: &[u8] = &[
        0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x01,
    ];
    let (tag, outer, rest) = tlv(der)?;
    if tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let (first_tag, algorithm, after) = tlv(outer)?;
    if first_tag == 0x02 {
        // Already an RSAPublicKey: SEQUENCE { INTEGER n, INTEGER e }.
        return Some(der);
    }
    if first_tag != 0x30 || !algorithm.starts_with(RSA_ENCRYPTION) {
        return None;
    }
    let (bits_tag, bits, trailing) = tlv(after)?;
    if bits_tag != 0x03 || !trailing.is_empty() {
        return None;
    }
    let (&unused, key) = bits.split_first()?;
    (unused == 0 && !key.is_empty()).then_some(key)
}

/// One DER tag-length-value: (tag, contents, what follows).
fn tlv(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = input.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (length, rest) = if first < 0x80 {
        (usize::from(first), rest)
    } else {
        let count = usize::from(first & 0x7F);
        if count == 0 || count > 2 || rest.len() < count {
            return None;
        }
        let length = rest[..count]
            .iter()
            .fold(0usize, |acc, byte| (acc << 8) | usize::from(*byte));
        (length, &rest[count..])
    };
    if rest.len() < length {
        return None;
    }
    Some((tag, &rest[..length], &rest[length..]))
}

/// A DNS name of letters, digits, `-` and `_`, in labels of 1 to 63 that do
/// not start or end with `-`, at most 253 in all. Such a name can never be
/// read as an option by a lookup tool.
fn dns_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

/// Base64 with folding whitespace removed; `None` when not base64.
fn base64(text: &str) -> Option<Vec<u8>> {
    let compact: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    base64::engine::general_purpose::STANDARD
        .decode(compact)
        .ok()
}

/// `tag=value; tag=value` with folding whitespace around tags and values
/// trimmed; `None` when a part has no `=` or a tag repeats.
fn tag_list(text: &str) -> Option<Vec<(String, String)>> {
    let mut tags: Vec<(String, String)> = Vec::new();
    for part in text.split(';') {
        if part.trim().is_empty() {
            continue;
        }
        let (tag, value) = part.split_once('=')?;
        let tag = tag.trim().to_owned();
        if tag.is_empty() || tags.iter().any(|(seen, _)| *seen == tag) {
            return None;
        }
        tags.push((tag, value.trim().to_owned()));
    }
    Some(tags)
}

/// The tags of one DKIM-Signature field.
struct Tags(Vec<(String, String)>);

impl Tags {
    fn read(field: &Field<'_>) -> Option<Self> {
        if field.raw.len() > MAX_SIGNATURE_FIELD_BYTES {
            return None;
        }
        let value = unfolded_value(field.raw);
        tag_list(&value).map(Self)
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(tag, _)| tag == name)
            .map(|(_, value)| value.as_str())
    }

    fn domain(&self) -> Option<&str> {
        self.get("d").map(|d| d.trim_end_matches('.'))
    }
}

/// One header field: its whole raw text, continuation lines and final CRLF
/// included.
struct Field<'a> {
    raw: &'a [u8],
}

impl Field<'_> {
    fn name(&self) -> &[u8] {
        let end = self
            .raw
            .iter()
            .position(|&b| b == b':')
            .unwrap_or(self.raw.len());
        trim_wsp_end(&self.raw[..end])
    }

    fn is(&self, name: &str) -> bool {
        self.name().eq_ignore_ascii_case(name.as_bytes())
    }
}

/// Every line ending as CRLF (a bare LF becomes CRLF).
fn crlf(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + raw.len() / 32);
    for (at, &byte) in raw.iter().enumerate() {
        if byte == b'\n' && (at == 0 || raw[at - 1] != b'\r') {
            out.push(b'\r');
        }
        out.push(byte);
    }
    out
}

/// The header fields and the body (after the empty line).
fn split(message: &[u8]) -> Option<(Vec<Field<'_>>, &[u8])> {
    let mut fields: Vec<Field<'_>> = Vec::new();
    let mut at = 0;
    while at < message.len() {
        if message[at..].starts_with(b"\r\n") {
            return Some((fields, &message[at + 2..]));
        }
        let start = at;
        // A field runs to the CRLF that is not followed by a space or tab.
        loop {
            let line_end = message[at..]
                .windows(2)
                .position(|pair| pair == b"\r\n")
                .map(|offset| at + offset + 2)?;
            at = line_end;
            if !matches!(message.get(at), Some(b' ' | b'\t')) {
                break;
            }
        }
        let raw = &message[start..at];
        if !raw.contains(&b':') || matches!(raw.first(), Some(b' ' | b'\t')) {
            return None;
        }
        fields.push(Field { raw });
        if fields.len() > MAX_FIELDS {
            return None;
        }
    }
    // Headers only, no body: an empty body.
    Some((fields, &[]))
}

fn is_wsp(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

fn trim_wsp_end(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .rposition(|&b| !is_wsp(b))
        .map_or(0, |at| at + 1);
    &bytes[..end]
}

/// The value of a raw field with folding removed (CRLF before whitespace),
/// trimmed. Lossy for bytes that are not UTF-8.
fn unfolded_value(raw: &[u8]) -> String {
    let colon = raw.iter().position(|&b| b == b':').unwrap_or(raw.len());
    let value = raw.get(colon + 1..).unwrap_or(&[]);
    let mut out = Vec::with_capacity(value.len());
    let mut at = 0;
    while at < value.len() {
        if value[at..].starts_with(b"\r\n") {
            at += 2;
            continue;
        }
        out.push(value[at]);
        at += 1;
    }
    String::from_utf8_lossy(&out).trim().to_owned()
}

/// A field as hashed under `canon`, ending in CRLF.
fn canonical_field(raw: &[u8], canon: Canon) -> Vec<u8> {
    match canon {
        Canon::Simple => raw.to_vec(),
        Canon::Relaxed => {
            let colon = raw.iter().position(|&b| b == b':').unwrap_or(raw.len());
            let name = trim_wsp_end(&raw[..colon]).to_ascii_lowercase();
            let value = raw.get(colon + 1..).unwrap_or(&[]);
            // Unfold, then every run of whitespace becomes one space.
            let mut unfolded = Vec::with_capacity(value.len());
            let mut at = 0;
            while at < value.len() {
                if value[at..].starts_with(b"\r\n") {
                    at += 2;
                    continue;
                }
                unfolded.push(value[at]);
                at += 1;
            }
            let mut out = name;
            out.push(b':');
            let mut pending_space = false;
            let mut started = false;
            for &byte in &unfolded {
                if is_wsp(byte) {
                    pending_space = started;
                    continue;
                }
                if pending_space {
                    out.push(b' ');
                    pending_space = false;
                }
                out.push(byte);
                started = true;
            }
            out.extend_from_slice(b"\r\n");
            out
        }
    }
}

/// The DKIM-Signature field with the value of its `b=` tag removed (the
/// signature cannot sign itself); everything else, folding included, stays.
fn without_b_value(raw: &[u8]) -> Vec<u8> {
    let colon = raw.iter().position(|&b| b == b':').unwrap_or(raw.len());
    let mut out = raw[..colon].to_vec();
    out.push(b':');
    let value = raw.get(colon + 1..).unwrap_or(&[]);
    // Keep the field's own line end apart from the tag list.
    let (list, end) = match value.strip_suffix(b"\r\n") {
        Some(list) => (list, &b"\r\n"[..]),
        None => (value, &b""[..]),
    };
    let mut first = true;
    for part in list.split(|&b| b == b';') {
        if !first {
            out.push(b';');
        }
        first = false;
        let eq = part.iter().position(|&b| b == b'=');
        let is_b = eq.is_some_and(|eq| {
            let tag: Vec<u8> = part[..eq]
                .iter()
                .copied()
                .filter(|&b| !is_wsp(b) && b != b'\r' && b != b'\n')
                .collect();
            tag == b"b"
        });
        match (is_b, eq) {
            (true, Some(eq)) => out.extend_from_slice(&part[..=eq]),
            _ => out.extend_from_slice(part),
        }
    }
    out.extend_from_slice(end);
    out
}

/// The body lines (each with its CRLF) of a body.
fn lines(body: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < body.len() {
        let end = body[start..]
            .windows(2)
            .position(|pair| pair == b"\r\n")
            .map_or(body.len(), |offset| start + offset + 2);
        lines.push(&body[start..end]);
        start = end;
    }
    lines
}

/// Simple body: trailing empty lines removed, one CRLF at the end; an empty
/// body is a single CRLF.
fn simple_body(body: &[u8]) -> Vec<u8> {
    let mut out = body.to_vec();
    while out.ends_with(b"\r\n\r\n") {
        out.truncate(out.len() - 2);
    }
    if out.is_empty() || out == b"\r\n" {
        return b"\r\n".to_vec();
    }
    if !out.ends_with(b"\r\n") {
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// Relaxed body: whitespace at line ends removed, runs of whitespace made one
/// space, trailing empty lines removed; an empty body stays empty.
fn relaxed_body(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    for line in lines(body) {
        let content = line.strip_suffix(b"\r\n").unwrap_or(line);
        let content = trim_wsp_end(content);
        let mut pending_space = false;
        for &byte in content {
            if is_wsp(byte) {
                pending_space = true;
                continue;
            }
            if pending_space {
                out.push(b' ');
                pending_space = false;
            }
            out.push(byte);
        }
        out.extend_from_slice(b"\r\n");
    }
    while out.ends_with(b"\r\n\r\n") {
        out.truncate(out.len() - 2);
    }
    if out == b"\r\n" {
        out.clear();
    }
    out
}

/// The TXT records in `dig +short TXT` output: one record per line, each a
/// run of quoted strings joined without separators. Unquoted or broken lines
/// are skipped; `\"`, `\\` and `\DDD` escapes are undone.
#[must_use]
pub fn txt_from_dig(output: &str) -> Vec<Vec<u8>> {
    let mut records = Vec::new();
    for line in output.lines().take(MAX_KEY_RECORDS * 4) {
        let line = line.trim();
        if !line.starts_with('"') {
            continue;
        }
        let bytes = line.as_bytes();
        let mut record = Vec::new();
        let mut at = 0;
        let mut ok = true;
        while at < bytes.len() {
            match bytes[at] {
                b' ' | b'\t' => at += 1,
                b'"' => {
                    at += 1;
                    loop {
                        match bytes.get(at) {
                            None => {
                                ok = false;
                                break;
                            }
                            Some(b'"') => {
                                at += 1;
                                break;
                            }
                            Some(b'\\') => {
                                let digits = bytes
                                    .get(at + 1..at + 4)
                                    .filter(|d| d.iter().all(u8::is_ascii_digit));
                                if let Some(value) = digits
                                    .and_then(|d| std::str::from_utf8(d).ok())
                                    .and_then(|d| d.parse::<u8>().ok())
                                {
                                    record.push(value);
                                    at += 4;
                                } else if let Some(&next) = bytes.get(at + 1) {
                                    record.push(next);
                                    at += 2;
                                } else {
                                    ok = false;
                                    break;
                                }
                            }
                            Some(&byte) => {
                                record.push(byte);
                                at += 1;
                            }
                        }
                    }
                    if !ok {
                        break;
                    }
                }
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok && record.len() <= MAX_KEY_RECORD_BYTES {
            records.push(record);
        }
    }
    records
}

#[cfg(test)]
#[path = "dkim_tests.rs"]
mod tests;
