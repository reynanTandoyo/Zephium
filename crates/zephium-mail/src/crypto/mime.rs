//! Protected MIME (T-712): wraps an outgoing message as PGP/MIME (RFC 3156)
//! or S/MIME (RFC 8551), and finds and opens a protected incoming one.
//!
//! Outgoing: the composed message is split into its outer header fields and
//! its content (the `Content-*` fields and the body). The content is what is
//! signed or encrypted, byte for byte as composed (CRLF, and mail-builder
//! already quotes trailing white space, so the signed bytes survive
//! transport); the outer fields stay as they were.
//!
//! Incoming: only the top-level structure is looked at: `multipart/signed`,
//! `multipart/encrypted`, `application/pkcs7-mime`, and inline PGP in a
//! plain-text message. The opened content is parsed as a message with the
//! outer header fields, so subject and senders stay those of the envelope.

use mail_parser::{MessageParser, MimeHeaders, PartType};

use super::keys::KeyPlan;
use super::{Crypto, CryptoProblem, Protection, Protocol, Security, Signature, SignatureState};
use crate::limits::{MAX_BODY_TEXT_BYTES, MAX_MESSAGE_BYTES};
use crate::model::MessageBody;

const CRLF: &[u8] = b"\r\n";
/// How deep layers (encrypted around signed) are opened.
const MAX_LAYERS: usize = 2;

/// The content types that mark a protected message in a parsed body.
const PROTECTED_TYPES: &[&str] = &[
    "application/pgp-encrypted",
    "application/pgp-signature",
    "application/pkcs7-mime",
    "application/x-pkcs7-mime",
    "application/pkcs7-signature",
    "application/x-pkcs7-signature",
];

/// True when a parsed body shows signs of protection, so the raw message is
/// worth reading for [`open`]. Cheap; false positives only cost a fetch.
#[must_use]
pub fn looks_protected(body: &MessageBody) -> bool {
    body.attachments.iter().any(|attachment| {
        let kind = attachment.content_type.to_ascii_lowercase();
        PROTECTED_TYPES
            .iter()
            .any(|protected| kind.starts_with(protected))
    }) || body.text.as_deref().is_some_and(|text| {
        text.contains("-----BEGIN PGP MESSAGE-----")
            || text.contains("-----BEGIN PGP SIGNED MESSAGE-----")
    })
}

// ---------------------------------------------------------------------------
// Header and multipart splitting
// ---------------------------------------------------------------------------

/// A message's header fields (each with its line break, folded lines kept
/// together) and its body.
struct Entity<'a> {
    fields: Vec<&'a [u8]>,
    body: &'a [u8],
}

fn split_entity(raw: &[u8]) -> Option<Entity<'_>> {
    let (head_end, body_start) = if let Some(at) = find(raw, b"\r\n\r\n") {
        (at + 2, at + 4)
    } else {
        let at = find(raw, b"\n\n")?;
        (at + 1, at + 2)
    };
    let head = &raw[..head_end];
    let mut fields: Vec<&[u8]> = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < head.len() {
        let line_end = head[index..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(head.len(), |at| index + at + 1);
        let next = head.get(line_end);
        // A field ends where the next line does not start with white space.
        if !matches!(next, Some(b' ' | b'\t')) {
            fields.push(&head[start..line_end]);
            start = line_end;
        }
        index = line_end;
    }
    Some(Entity {
        fields,
        body: &raw[body_start..],
    })
}

fn field_name(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == b':').unwrap_or(0);
    String::from_utf8_lossy(&field[..end])
        .trim()
        .to_ascii_lowercase()
}

fn is_content_field(field: &[u8]) -> bool {
    field_name(field).starts_with("content-")
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The body parts of a multipart body, each without the line break that
/// belongs to the following delimiter (RFC 2046 §5.1.1).
fn multipart_parts<'a>(body: &'a [u8], boundary: &str) -> Vec<&'a [u8]> {
    let delimiter = format!("--{boundary}");
    let delimiter = delimiter.as_bytes();
    // Every delimiter line: its start, and where the part after it starts.
    let mut lines: Vec<(usize, usize, bool)> = Vec::new();
    let mut index = 0;
    while index < body.len() {
        let line_end = body[index..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(body.len(), |at| index + at + 1);
        let line = &body[index..line_end];
        if line.starts_with(delimiter) {
            let rest = &line[delimiter.len()..];
            let close = rest.starts_with(b"--");
            let trailing = if close { &rest[2..] } else { rest };
            if trailing
                .iter()
                .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
            {
                lines.push((index, line_end, close));
                if close {
                    break;
                }
            }
        }
        index = line_end;
    }
    let mut parts = Vec::new();
    for pair in lines.windows(2) {
        let (_, part_start, close) = pair[0];
        if close {
            break;
        }
        let (next_start, _, _) = pair[1];
        let mut end = next_start;
        if end > part_start && body[end - 1] == b'\n' {
            end -= 1;
            if end > part_start && body[end - 1] == b'\r' {
                end -= 1;
            }
        }
        parts.push(&body[part_start..end.max(part_start)]);
    }
    parts
}

/// Turns lone LF line breaks into CRLF, the canonical form signatures are
/// made over (RFC 3156 §5, RFC 8551 §3.1.1).
fn canonical(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 40);
    let mut previous = 0u8;
    for &byte in bytes {
        if byte == b'\n' && previous != b'\r' {
            out.push(b'\r');
        }
        out.push(byte);
        previous = byte;
    }
    out
}

fn boundary() -> String {
    format!(
        "zephium-{}",
        ulid::Ulid::new().to_string().to_ascii_lowercase()
    )
}

fn base64_lines(bytes: &[u8]) -> Vec<u8> {
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    let mut out = Vec::with_capacity(encoded.len() + encoded.len() / 76 * 2 + 2);
    for chunk in encoded.as_bytes().chunks(76) {
        out.extend_from_slice(chunk);
        out.extend_from_slice(CRLF);
    }
    out
}

// ---------------------------------------------------------------------------
// Outgoing
// ---------------------------------------------------------------------------

/// Wraps a composed message (CRLF line breaks, as [`crate::smtp::compose`]
/// writes it) as asked. `plan` holds the keys, already checked complete.
///
/// # Errors
/// What GnuPG refused, or `Malformed` for a message without a header.
pub fn protect(
    crypto: &dyn Crypto,
    raw: &[u8],
    protection: Protection,
    plan: &KeyPlan,
) -> Result<Vec<u8>, CryptoProblem> {
    if protection.is_none() {
        return Ok(raw.to_vec());
    }
    if !crypto.available(protection.protocol) {
        return Err(CryptoProblem::NoTool);
    }
    let entity = split_entity(raw).ok_or(CryptoProblem::Malformed)?;
    let mut inner = Vec::with_capacity(raw.len());
    let mut outer: Vec<u8> = Vec::new();
    for field in &entity.fields {
        if is_content_field(field) {
            inner.extend_from_slice(field);
        } else {
            outer.extend_from_slice(field);
        }
    }
    inner.extend_from_slice(CRLF);
    inner.extend_from_slice(entity.body);
    let inner = canonical(&inner);
    let signer = || plan.signer.as_deref().ok_or(CryptoProblem::NotFound);
    let wrapped = match (protection.protocol, protection.sign, protection.encrypt) {
        (Protocol::OpenPgp, true, false) => {
            let signed = crypto.sign_detached(Protocol::OpenPgp, signer()?, &inner)?;
            pgp_signed(&inner, &signed.signature, &signed.micalg)
        }
        (Protocol::OpenPgp, sign, true) => {
            let signer = if sign { Some(signer()?) } else { None };
            let armored = crypto.encrypt(Protocol::OpenPgp, &plan.recipients, signer, &inner)?;
            pgp_encrypted(&armored)
        }
        (Protocol::Smime, true, false) => {
            let signed = crypto.sign_detached(Protocol::Smime, signer()?, &inner)?;
            smime_signed(&inner, &signed.signature, &signed.micalg)
        }
        (Protocol::Smime, sign, true) => {
            let content = if sign {
                let signed = crypto.sign_detached(Protocol::Smime, signer()?, &inner)?;
                smime_signed(&inner, &signed.signature, &signed.micalg)
            } else {
                inner
            };
            let der = crypto.encrypt(Protocol::Smime, &plan.recipients, None, &content)?;
            smime_enveloped(&der)
        }
        (_, false, false) => return Ok(raw.to_vec()),
    };
    let mut out = outer;
    if !entity
        .fields
        .iter()
        .any(|field| field_name(field) == "mime-version")
    {
        out.extend_from_slice(b"MIME-Version: 1.0\r\n");
    }
    out.extend_from_slice(&wrapped);
    if out.len() > MAX_MESSAGE_BYTES {
        return Err(CryptoProblem::TooLarge);
    }
    Ok(out)
}

/// A `multipart/signed` entity (its header fields and body) around
/// `content`, which is kept byte for byte.
fn multipart_signed(
    content: &[u8],
    micalg: &str,
    protocol: &str,
    preamble: &str,
    signature_part: &[u8],
) -> Vec<u8> {
    let boundary = boundary();
    let mut out = format!(
        "Content-Type: multipart/signed; micalg=\"{micalg}\";\r\n protocol=\"{protocol}\";\r\n boundary=\"{boundary}\"\r\n\r\n{preamble}\r\n--{boundary}\r\n"
    )
    .into_bytes();
    out.extend_from_slice(content);
    out.extend_from_slice(format!("\r\n--{boundary}\r\n").as_bytes());
    out.extend_from_slice(signature_part);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

fn pgp_signed(content: &[u8], armored: &[u8], micalg: &str) -> Vec<u8> {
    let mut part = b"Content-Type: application/pgp-signature; name=\"signature.asc\"\r\n\
Content-Description: OpenPGP digital signature\r\n\
Content-Disposition: attachment; filename=\"signature.asc\"\r\n\r\n"
        .to_vec();
    part.extend_from_slice(trim_end(&canonical(armored)));
    multipart_signed(
        content,
        micalg,
        "application/pgp-signature",
        "This is an OpenPGP/MIME signed message (RFC 4880 and 3156)",
        &part,
    )
}

fn smime_signed(content: &[u8], der: &[u8], micalg: &str) -> Vec<u8> {
    let mut part = b"Content-Type: application/pkcs7-signature; name=\"smime.p7s\"\r\n\
Content-Transfer-Encoding: base64\r\n\
Content-Disposition: attachment; filename=\"smime.p7s\"\r\n\
Content-Description: S/MIME Cryptographic Signature\r\n\r\n"
        .to_vec();
    part.extend_from_slice(trim_end(&base64_lines(der)));
    multipart_signed(
        content,
        micalg,
        "application/pkcs7-signature",
        "This is a cryptographically signed message in MIME format.",
        &part,
    )
}

fn pgp_encrypted(armored: &[u8]) -> Vec<u8> {
    let boundary = boundary();
    let mut out = format!(
        "Content-Type: multipart/encrypted;\r\n protocol=\"application/pgp-encrypted\";\r\n boundary=\"{boundary}\"\r\n\r\n\
This is an OpenPGP/MIME encrypted message (RFC 4880 and 3156)\r\n\
--{boundary}\r\n\
Content-Type: application/pgp-encrypted\r\n\
Content-Description: PGP/MIME version identification\r\n\r\n\
Version: 1\r\n\r\n\
--{boundary}\r\n\
Content-Type: application/octet-stream; name=\"encrypted.asc\"\r\n\
Content-Description: OpenPGP encrypted message\r\n\
Content-Disposition: inline; filename=\"encrypted.asc\"\r\n\r\n"
    )
    .into_bytes();
    out.extend_from_slice(trim_end(&canonical(armored)));
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

fn smime_enveloped(der: &[u8]) -> Vec<u8> {
    let mut out = b"Content-Type: application/pkcs7-mime; smime-type=enveloped-data;\r\n name=\"smime.p7m\"\r\n\
Content-Transfer-Encoding: base64\r\n\
Content-Disposition: attachment; filename=\"smime.p7m\"\r\n\
Content-Description: S/MIME Encrypted Message\r\n\r\n"
        .to_vec();
    out.extend_from_slice(&base64_lines(der));
    out
}

fn trim_end(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .rposition(|b| !matches!(b, b'\r' | b'\n' | b' ' | b'\t'))
        .map_or(0, |at| at + 1);
    &bytes[..end]
}

// ---------------------------------------------------------------------------
// Incoming
// ---------------------------------------------------------------------------

/// A protected structure found at the top of a message.
#[derive(Debug, Eq, PartialEq)]
enum Found {
    PgpEncrypted { armored: Vec<u8> },
    PgpSigned { data: Vec<u8>, signature: Vec<u8> },
    SmimeEnveloped { der: Vec<u8> },
    SmimeOpaque { der: Vec<u8> },
    SmimeSigned { data: Vec<u8>, signature: Vec<u8> },
    PgpInline { block: Vec<u8>, encrypted: bool },
}

impl Found {
    fn protocol(&self) -> Protocol {
        match self {
            Self::PgpEncrypted { .. } | Self::PgpSigned { .. } | Self::PgpInline { .. } => {
                Protocol::OpenPgp
            }
            _ => Protocol::Smime,
        }
    }

    fn encrypted(&self) -> bool {
        match self {
            Self::PgpEncrypted { .. } | Self::SmimeEnveloped { .. } => true,
            Self::PgpInline { encrypted, .. } => *encrypted,
            _ => false,
        }
    }
}

/// The decoded body of one MIME entity (its own header fields included).
fn decoded_body(entity: &[u8]) -> Option<Vec<u8>> {
    let message = MessageParser::default().parse(entity)?;
    let root = message.root_part();
    Some(match &root.body {
        PartType::Binary(bytes) | PartType::InlineBinary(bytes) => bytes.to_vec(),
        PartType::Text(text) | PartType::Html(text) => text.as_bytes().to_vec(),
        PartType::Message(inner) => inner.raw_message().to_vec(),
        PartType::Multipart(_) => return None,
    })
}

fn content_type_of(entity: &[u8]) -> Option<(String, Vec<(String, String)>)> {
    let message = MessageParser::default().parse_headers(entity)?;
    let content_type = message.root_part().content_type()?;
    let kind = format!(
        "{}/{}",
        content_type.ctype(),
        content_type.subtype().unwrap_or("")
    )
    .to_ascii_lowercase();
    let attributes = content_type
        .attributes()
        .unwrap_or(&[])
        .iter()
        .map(|attribute| {
            (
                attribute.name.to_ascii_lowercase(),
                attribute.value.to_string(),
            )
        })
        .collect();
    Some((kind, attributes))
}

fn attribute<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn detect(raw: &[u8]) -> Option<Found> {
    let (kind, attributes) = content_type_of(raw)?;
    let entity = split_entity(raw)?;
    match kind.as_str() {
        "multipart/encrypted" => {
            let protocol = attribute(&attributes, "protocol")?.to_ascii_lowercase();
            if protocol != "application/pgp-encrypted" {
                return None;
            }
            let parts = multipart_parts(entity.body, attribute(&attributes, "boundary")?);
            let armored = decoded_body(parts.get(1)?)?;
            Some(Found::PgpEncrypted { armored })
        }
        "multipart/signed" => {
            let protocol = attribute(&attributes, "protocol")?.to_ascii_lowercase();
            let parts = multipart_parts(entity.body, attribute(&attributes, "boundary")?);
            let (data, signature) = (parts.first()?, parts.get(1)?);
            let data = canonical(data);
            let signature = decoded_body(signature)?;
            match protocol.as_str() {
                "application/pgp-signature" => Some(Found::PgpSigned { data, signature }),
                "application/pkcs7-signature" | "application/x-pkcs7-signature" => {
                    Some(Found::SmimeSigned { data, signature })
                }
                _ => None,
            }
        }
        "application/pkcs7-mime" | "application/x-pkcs7-mime" => {
            let der = decoded_body(raw)?;
            match attribute(&attributes, "smime-type").map(str::to_ascii_lowercase) {
                Some(kind) if kind == "signed-data" => Some(Found::SmimeOpaque { der }),
                Some(kind) if kind != "enveloped-data" && kind != "authenveloped-data" => None,
                _ => Some(Found::SmimeEnveloped { der }),
            }
        }
        "text/plain" => {
            let text = decoded_body(raw)?;
            inline_block(&text)
        }
        _ => None,
    }
}

/// The armored block of an inline PGP message, from its BEGIN line through
/// its END line.
fn inline_block(text: &[u8]) -> Option<Found> {
    for (begin, end, encrypted) in [
        (
            &b"-----BEGIN PGP MESSAGE-----"[..],
            &b"-----END PGP MESSAGE-----"[..],
            true,
        ),
        (
            b"-----BEGIN PGP SIGNED MESSAGE-----",
            b"-----END PGP SIGNATURE-----",
            false,
        ),
    ] {
        let Some(start) = find(text, begin) else {
            continue;
        };
        // The BEGIN line must start a line.
        if start > 0 && text[start - 1] != b'\n' {
            continue;
        }
        let Some(stop) = find(&text[start..], end) else {
            continue;
        };
        let block = &text[start..start + stop + end.len()];
        return Some(Found::PgpInline {
            block: canonical(block),
            encrypted,
        });
    }
    None
}

/// What [`open`] made of a protected message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Opened {
    /// The body to show: the opened content, or the message as it came.
    pub body: MessageBody,
    /// The message with its content opened, for reading attachments; `None`
    /// when nothing was decrypted (the original stands).
    pub raw: Option<Vec<u8>>,
}

/// Opens a protected message: decrypts it, checks its signature, and parses
/// what is inside. `None` when it is not protected. A message that cannot be
/// opened comes back as it was, with the reason in its `security`.
#[must_use]
pub fn open(crypto: &dyn Crypto, raw: &[u8]) -> Option<Opened> {
    if raw.len() > MAX_MESSAGE_BYTES {
        return None;
    }
    let found = detect(raw)?;
    let protocol = found.protocol();
    let mut security = Security {
        protocol,
        encrypted: found.encrypted(),
        signature: None,
        problem: None,
    };
    let as_it_came = || crate::mime::parse_message(raw).ok();
    if !crypto.available(protocol) {
        security.problem = Some(CryptoProblem::NoTool);
        let mut body = as_it_came()?;
        body.security = Some(security);
        return Some(Opened { body, raw: None });
    }
    let outcome = open_layers(crypto, raw, found, &mut security, 0);
    let (mut body, opened) = match outcome {
        Ok(Some(opened)) => match crate::mime::parse_message(&opened) {
            Ok(body) => (body, Some(opened)),
            Err(_) => {
                security.problem = Some(CryptoProblem::Malformed);
                (as_it_came()?, None)
            }
        },
        Ok(None) => (as_it_came()?, None),
        Err(problem) => {
            security.problem = Some(problem);
            (as_it_came()?, None)
        }
    };
    let senders: Vec<String> = body
        .header
        .from
        .iter()
        .map(|address| address.email.to_ascii_lowercase())
        .collect();
    if let Some(signature) = &mut security.signature {
        signature.matches_sender = signature
            .signer_emails
            .iter()
            .any(|email| senders.contains(email));
    }
    body.security = Some(security);
    Some(Opened { body, raw: opened })
}

/// The message with its envelope fields and `content` (a whole MIME entity:
/// its own `Content-*` fields, a blank line, its body).
fn rewrap(raw: &[u8], content: &[u8]) -> Option<Vec<u8>> {
    let entity = split_entity(raw)?;
    let mut out = Vec::with_capacity(raw.len().max(content.len()) + 256);
    for field in &entity.fields {
        if !is_content_field(field) {
            out.extend_from_slice(field);
        }
    }
    out.extend_from_slice(content);
    (out.len() <= MAX_MESSAGE_BYTES).then_some(out)
}

/// Opens one layer, and the signature inside an encryption. `Ok(None)` when
/// the content stays the one that came (a detached signature was checked).
fn open_layers(
    crypto: &dyn Crypto,
    raw: &[u8],
    found: Found,
    security: &mut Security,
    depth: usize,
) -> Result<Option<Vec<u8>>, CryptoProblem> {
    if depth >= MAX_LAYERS {
        return Ok(None);
    }
    match found {
        Found::PgpSigned { data, signature } | Found::SmimeSigned { data, signature } => {
            let protocol = security.protocol;
            let checked = crypto
                .verify_detached(protocol, &data, &signature)
                .unwrap_or_else(|_| failed_signature());
            set_signature(checked, security);
            if depth == 0 {
                Ok(None)
            } else {
                // Inside an encryption: the signed content is what is shown.
                Ok(rewrap(raw, &data))
            }
        }
        Found::PgpEncrypted { armored } => {
            let decrypted = crypto.decrypt(Protocol::OpenPgp, &armored)?;
            if let Some(signature) = decrypted.signature {
                set_signature(signature, security);
            }
            let opened = rewrap(raw, &decrypted.plain).ok_or(CryptoProblem::TooLarge)?;
            inner_layer(crypto, opened, security, depth)
        }
        Found::SmimeEnveloped { der } => {
            let decrypted = crypto.decrypt(Protocol::Smime, &der)?;
            let opened = rewrap(raw, &decrypted.plain).ok_or(CryptoProblem::TooLarge)?;
            inner_layer(crypto, opened, security, depth)
        }
        Found::SmimeOpaque { der } => {
            let (content, signature) = match crypto.verify_opaque(Protocol::Smime, &der) {
                Ok(found) => found,
                Err(problem) => {
                    set_signature(failed_signature(), security);
                    return Err(problem);
                }
            };
            set_signature(signature, security);
            let opened = rewrap(raw, &content).ok_or(CryptoProblem::TooLarge)?;
            inner_layer(crypto, opened, security, depth)
        }
        Found::PgpInline { block, encrypted } => {
            let (plain, signature) = if encrypted {
                match crypto.decrypt(Protocol::OpenPgp, &block) {
                    Ok(decrypted) => (decrypted.plain, decrypted.signature),
                    // A signed (not encrypted) `PGP MESSAGE` block.
                    Err(CryptoProblem::DecryptFailed | CryptoProblem::Malformed) => {
                        security.encrypted = false;
                        let (plain, signature) = crypto.verify_opaque(Protocol::OpenPgp, &block)?;
                        (plain, Some(signature))
                    }
                    Err(problem) => return Err(problem),
                }
            } else {
                let (plain, signature) = crypto.verify_opaque(Protocol::OpenPgp, &block)?;
                (plain, Some(signature))
            };
            if let Some(signature) = signature {
                set_signature(signature, security);
            }
            let text = String::from_utf8_lossy(&plain);
            let text: String = text.chars().take(MAX_BODY_TEXT_BYTES / 4).collect();
            let mut content =
                b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n"
                    .to_vec();
            content.extend_from_slice(&canonical(text.as_bytes()));
            Ok(rewrap(raw, &content))
        }
    }
}

/// After decrypting: a signed layer inside is checked and unwrapped too.
fn inner_layer(
    crypto: &dyn Crypto,
    opened: Vec<u8>,
    security: &mut Security,
    depth: usize,
) -> Result<Option<Vec<u8>>, CryptoProblem> {
    match detect(&opened) {
        Some(
            inner @ (Found::PgpSigned { .. }
            | Found::SmimeSigned { .. }
            | Found::SmimeOpaque { .. }),
        ) if inner.protocol() == security.protocol => {
            match open_layers(crypto, &opened, inner, security, depth + 1)? {
                Some(unwrapped) => Ok(Some(unwrapped)),
                None => Ok(Some(opened)),
            }
        }
        _ => Ok(Some(opened)),
    }
}

/// Keeps the outermost signature found: the one the sender made last.
fn set_signature(signature: Signature, security: &mut Security) {
    if security.signature.is_none() {
        security.signature = Some(signature);
    }
}

fn failed_signature() -> Signature {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipart_parts_keep_bytes_and_drop_the_delimiter_line_break() {
        let body = b"preamble\r\n--b\r\nContent-Type: text/plain\r\n\r\nhi\r\n--b\r\nsig\r\n--b--\r\nepilogue";
        let parts = multipart_parts(body, "b");
        assert_eq!(
            parts,
            vec![&b"Content-Type: text/plain\r\n\r\nhi"[..], &b"sig"[..]]
        );
        // A line that only starts like the boundary is content.
        let tricky = b"--b\r\nx\r\n--bb\r\ny\r\n--b--\r\n";
        assert_eq!(multipart_parts(tricky, "b"), vec![&b"x\r\n--bb\r\ny"[..]]);
        assert!(multipart_parts(b"no parts", "b").is_empty());
    }

    #[test]
    fn header_fields_are_split_with_their_folded_lines() {
        let raw = b"From: a@x.org\r\nContent-Type: text/plain;\r\n charset=utf-8\r\nSubject: s\r\n\r\nbody";
        let entity = split_entity(raw).unwrap();
        assert_eq!(entity.fields.len(), 3);
        assert_eq!(
            entity.fields[1],
            b"Content-Type: text/plain;\r\n charset=utf-8\r\n"
        );
        assert!(is_content_field(entity.fields[1]));
        assert_eq!(entity.body, b"body");
        assert_eq!(canonical(b"a\nb\r\nc"), b"a\r\nb\r\nc");
    }

    #[test]
    fn inline_blocks_are_found_only_at_a_line_start() {
        let text =
            b"Hi\r\n-----BEGIN PGP MESSAGE-----\r\n\r\nabc\r\n-----END PGP MESSAGE-----\r\nbye";
        let found = inline_block(text).unwrap();
        assert!(matches!(
            found,
            Found::PgpInline {
                encrypted: true,
                ..
            }
        ));
        assert!(
            inline_block(b"quoted: -----BEGIN PGP MESSAGE----- x -----END PGP MESSAGE-----")
                .is_none()
        );
    }
}
