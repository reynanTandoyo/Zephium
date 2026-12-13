//! MIME parsing into the safe model (T-0021). Input is a hostile byte string:
//! sizes are checked first, text is capped, file names are sanitised and
//! nothing is executed or fetched.

use std::borrow::Cow;

use mail_parser::{Address as ParsedAddress, HeaderValue, MessageParser, MimeHeaders, PartType};

use crate::error::{MailError, Result};
use crate::limits::{
    MAX_ADDRESSES, MAX_ATTACHMENTS, MAX_BODY_TEXT_BYTES, MAX_HEADER_BYTES, MAX_INLINE_BYTES,
    MAX_MESSAGE_BYTES, MAX_PARTS, MAX_REFERENCES, MAX_SNIPPET_BYTES, MAX_SUBJECT_BYTES,
};
use crate::model::{Address, AttachmentInfo, InlineImage, MessageBody, MessageHeader};

fn cap(text: &str, max: usize) -> (String, bool) {
    if text.len() <= max {
        return (text.to_owned(), false);
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_owned(), true)
}

fn clean_line(text: &str, max: usize) -> String {
    let collapsed: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    cap(collapsed.trim(), max).0
}

fn addresses(value: Option<&ParsedAddress<'_>>) -> Vec<Address> {
    let Some(value) = value else {
        return Vec::new();
    };
    value
        .iter()
        .filter_map(|addr| {
            let email = addr.address()?.trim();
            if email.is_empty() || email.len() > 320 || email.chars().any(char::is_control) {
                return None;
            }
            Some(Address {
                name: addr
                    .name()
                    .map(|name| clean_line(name, 256))
                    .filter(|name| !name.is_empty()),
                email: email.to_owned(),
            })
        })
        .take(MAX_ADDRESSES)
        .collect()
}

fn id_list(value: &HeaderValue<'_>) -> Vec<String> {
    let clean = |id: &str| clean_line(id.trim_matches(|c| c == '<' || c == '>'), 998);
    match value {
        HeaderValue::Text(text) => vec![clean(text)],
        HeaderValue::TextList(list) => list.iter().map(|id| clean(id)).collect(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|id| !id.is_empty())
    .take(MAX_REFERENCES)
    .collect()
}

/// Reduces markup to its text for a list snippet. This is not sanitising:
/// the output is plain text and is only ever shown as text.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len().min(2048));
    let mut in_tag = false;
    let mut skip_until: Option<&str> = None;
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() && out.len() < 4096 {
        if let Some(close) = skip_until {
            match lower[i..].find(close) {
                Some(at) => {
                    i += at + close.len();
                    skip_until = None;
                    in_tag = true;
                }
                None => break,
            }
            continue;
        }
        let b = bytes[i];
        if in_tag {
            if b == b'>' {
                in_tag = false;
                out.push(' ');
            }
            i += 1;
        } else if b == b'<' {
            if lower[i..].starts_with("<style") {
                skip_until = Some("</style");
            } else if lower[i..].starts_with("<script") {
                skip_until = Some("</script");
            } else {
                in_tag = true;
            }
            i += 1;
        } else {
            let ch = html[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out.replace("&nbsp;", " ").replace("&amp;", "&")
}

fn strip_css_blocks(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut depth = 0usize;
    let mut candidate_start = 0usize;
    for ch in input.chars() {
        match ch {
            '{' => {
                if depth == 0 {
                    // Drop the preceding CSS selector segment back to the last sentence/newline/brace.
                    let prefix = &out[candidate_start..];
                    if let Some(last_sep) = prefix.rfind([';', '}', '\n', ':']) {
                        out.truncate(candidate_start + last_sep + 1);
                    } else if prefix.len() <= 64 {
                        out.truncate(candidate_start);
                    }
                }
                depth += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    candidate_start = out.len();
                    out.push(' ');
                }
            }
            _ if depth == 0 => {
                if matches!(ch, '.' | '!' | '?' | '\n') {
                    candidate_start = out.len() + ch.len_utf8();
                }
                out.push(ch);
            }
            _ => {}
        }
    }
    out
}

fn snippet(text: Option<Cow<'_, str>>, html: Option<Cow<'_, str>>) -> String {
    let source = match (text, html) {
        (Some(text), _) if !text.trim().is_empty() => text.into_owned(),
        (_, Some(html)) => strip_tags(&html),
        _ => String::new(),
    };
    let no_css = strip_css_blocks(&source);
    let squeezed = no_css.split_whitespace().collect::<Vec<_>>().join(" ");
    cap(&squeezed, MAX_SNIPPET_BYTES).0
}

fn header_from(message: &mail_parser::Message<'_>, probe_text: bool) -> MessageHeader {
    let ctype = message.content_type().map(|c| {
        (
            c.ctype().to_ascii_lowercase(),
            c.subtype().map(str::to_ascii_lowercase),
        )
    });
    let has_attachments = match &ctype {
        Some((main, Some(sub))) => {
            main == "multipart" && matches!(sub.as_str(), "mixed" | "signed" | "report")
        }
        _ => false,
    } || message.attachment_count() > 0 && probe_text;
    MessageHeader {
        uid: 0,
        message_id: message
            .message_id()
            .map(|id| clean_line(id, 998))
            .filter(|id| !id.is_empty()),
        subject: clean_line(message.subject().unwrap_or(""), MAX_SUBJECT_BYTES),
        from: addresses(message.from()),
        to: addresses(message.to()),
        cc: addresses(message.cc()),
        date: message.date().map(mail_parser::DateTime::to_timestamp),
        flags: crate::model::Flags::default(),
        size: 0,
        has_attachments,
        snippet: String::new(),
        in_reply_to: id_list(message.in_reply_to()).into_iter().next(),
        references: id_list(message.references()),
    }
}

/// Parses the header block fetched for a list row. `text_probe` is the first
/// bytes of the body, used only for the snippet.
pub fn parse_list_header(header: &[u8], text_probe: Option<&[u8]>) -> Result<MessageHeader> {
    let header = &header[..header.len().min(MAX_HEADER_BYTES)];
    let mut joined = header.to_vec();
    if let Some(probe) = text_probe {
        if !joined.ends_with(b"\r\n\r\n") && !joined.ends_with(b"\n\n") {
            joined.extend_from_slice(b"\r\n\r\n");
        }
        joined.extend_from_slice(&probe[..probe.len().min(2048)]);
    }
    let message = MessageParser::default()
        .parse(&joined)
        .ok_or(MailError::Protocol)?;
    let mut parsed = header_from(&message, false);
    if let Some(probe) = text_probe {
        // The own walker first (T-715): it follows boundaries, nested parts,
        // transfer encodings and the declared charset over a cut-off probe.
        parsed.snippet = match walk_probe_snippet(header, probe) {
            Walk::Text(walked) => walked,
            // Attachments only (T-744): there is no text to preview.
            Walk::NoText => String::new(),
            Walk::Unknown => {
                let mut fallback = snippet(message.body_text(0), message.body_html(0));
                if snippet_looks_encoded(&fallback) || snippet_has_mime_junk(&fallback) {
                    match decode_probe_snippet(header, probe) {
                        Some(decoded) => fallback = decoded,
                        // Base64 that does not decode to text is a file (T-744).
                        None if snippet_is_base64_run(&fallback) => fallback.clear(),
                        None => {}
                    }
                }
                fallback
            }
        };
        parsed.snippet = repair_mojibake(&parsed.snippet);
        if snippet_has_mime_junk(&parsed.snippet) {
            parsed.snippet.clear();
        }
        parsed.snippet = plausible_snippet(parsed.snippet);
    }
    Ok(parsed)
}

/// The deepest nesting of multipart bodies the probe walker follows.
const MAX_PROBE_DEPTH: usize = 4;

/// What the headers of a message or part say about its body.
#[derive(Debug, Default)]
struct ProbePart {
    /// `type/subtype`, lower case; empty means `text/plain`.
    content_type: String,
    boundary: Option<String>,
    charset: Option<String>,
    encoding: String,
    /// `Content-Disposition: attachment`: a file, never a preview source.
    attachment: bool,
}

/// Reads Content-Type (type, boundary, charset) and Content-Transfer-Encoding
/// from a header block; folded lines are joined first.
fn probe_part(block: &[u8]) -> ProbePart {
    let text = String::from_utf8_lossy(block);
    let mut unfolded = String::with_capacity(text.len());
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        if line.starts_with([' ', '\t']) {
            unfolded.push(' ');
            unfolded.push_str(line.trim_start());
        } else {
            unfolded.push('\n');
            unfolded.push_str(line);
        }
    }
    let mut part = ProbePart::default();
    for line in unfolded.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "content-type" => {
                let mut pieces = value.split(';');
                part.content_type = pieces.next().unwrap_or("").trim().to_ascii_lowercase();
                for piece in pieces {
                    let Some((key, val)) = piece.split_once('=') else {
                        continue;
                    };
                    let val = val.trim().trim_matches('"').to_owned();
                    match key.trim().to_ascii_lowercase().as_str() {
                        "boundary" if !val.is_empty() && val.len() <= 200 => {
                            part.boundary = Some(val);
                        }
                        "charset" if !val.is_empty() && val.len() <= 45 => {
                            part.charset = Some(val.to_ascii_lowercase());
                        }
                        _ => {}
                    }
                }
            }
            "content-transfer-encoding" => {
                part.encoding = value.trim().to_ascii_lowercase();
            }
            "content-disposition" => {
                part.attachment = value.trim().to_ascii_lowercase().starts_with("attachment");
            }
            _ => {}
        }
    }
    part
}

/// Splits a part into its header block and body at the first blank line;
/// None when the probe ends inside the headers.
fn split_part(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    if let Some(pos) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((&bytes[..pos], &bytes[pos + 4..]));
    }
    bytes
        .windows(2)
        .position(|w| w == b"\n\n")
        .map(|pos| (&bytes[..pos], &bytes[pos + 2..]))
}

/// The byte ranges of the parts between `--boundary` lines; the last one may
/// be cut off by the end of the probe.
fn multipart_parts<'a>(body: &'a [u8], boundary: &str) -> Vec<&'a [u8]> {
    let delimiter = format!("--{boundary}");
    let delimiter = delimiter.as_bytes();
    let mut starts = Vec::new();
    let mut at = 0;
    while at + delimiter.len() <= body.len() {
        let line_start = at == 0 || body[at - 1] == b'\n';
        if line_start && body[at..].starts_with(delimiter) {
            let after = at + delimiter.len();
            if body[after..].starts_with(b"--") {
                starts.push((at, None));
                break;
            }
            let next_line = body[after..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(body.len(), |p| after + p + 1);
            starts.push((at, Some(next_line)));
            at = next_line;
            continue;
        }
        at += 1;
    }
    let mut parts = Vec::new();
    for (index, (_, content)) in starts.iter().enumerate() {
        let Some(content) = *content else {
            break;
        };
        let end = starts.get(index + 1).map_or(body.len(), |(next, _)| *next);
        let end = if end > content && body[..end].ends_with(b"\r\n") {
            end - 2
        } else if end > content && body[..end].ends_with(b"\n") {
            end - 1
        } else {
            end
        };
        if end >= content {
            parts.push(&body[content..end]);
        }
    }
    parts
}

/// Finds the first readable text in a (possibly multipart) body: plain text
/// first, then html.
fn probe_text(part: ProbePart, body: &[u8], depth: usize) -> Option<(ProbePart, &[u8])> {
    if part.content_type.starts_with("multipart/") {
        let boundary = part.boundary.as_deref()?;
        if depth >= MAX_PROBE_DEPTH {
            return None;
        }
        let mut html = None;
        for chunk in multipart_parts(body, boundary) {
            let Some((head, inner)) = split_part(chunk) else {
                continue;
            };
            let inner_part = probe_part(head);
            if let Some((found, bytes)) = probe_text(inner_part, inner, depth + 1) {
                if found.content_type == "text/html" {
                    html.get_or_insert((found, bytes));
                } else {
                    return Some((found, bytes));
                }
            }
        }
        return html;
    }
    let kind = if part.content_type.is_empty() {
        "text/plain"
    } else {
        part.content_type.as_str()
    };
    (!part.attachment && (kind == "text/plain" || kind == "text/html")).then_some((part, body))
}

/// UTF-8 of a cut-off byte prefix: a character cut by the probe's end is
/// dropped instead of turning the whole text into Latin-1.
fn utf8_prefix(bytes: &[u8]) -> Option<String> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text.to_owned()),
        Err(err) if err.error_len().is_none() => {
            Some(String::from_utf8_lossy(&bytes[..err.valid_up_to()]).into_owned())
        }
        Err(_) => None,
    }
}

fn decode_charset(bytes: &[u8], charset: Option<&str>) -> String {
    match charset {
        None | Some("utf-8" | "utf8" | "us-ascii" | "ascii") => {
            utf8_prefix(bytes).unwrap_or_else(|| {
                // Undeclared or mislabelled 8-bit text is most often Windows-1252.
                mail_parser::decoders::charsets::map::charset_decoder(b"windows-1252")
                    .map_or_else(|| String::from_utf8_lossy(bytes).into_owned(), |d| d(bytes))
            })
        }
        Some(name) => {
            match mail_parser::decoders::charsets::map::charset_decoder(name.as_bytes()) {
                Some(decoder) => decoder(bytes),
                None => String::from_utf8_lossy(bytes).into_owned(),
            }
        }
    }
}

/// What the probe walker found.
#[derive(Debug, Eq, PartialEq)]
enum Walk {
    /// The readable text of the first text part.
    Text(String),
    /// The structure is understood and holds no text part in the probe (only
    /// attachments, or the probe ends before any text): the snippet is empty.
    NoText,
    /// The structure is not understood; the older heuristics may try.
    Unknown,
}

/// The snippet from the probe through the own MIME walker.
fn walk_probe_snippet(header: &[u8], probe: &[u8]) -> Walk {
    let probe = &probe[..probe.len().min(2048)];
    let top = probe_part(header);
    // A multipart with a boundary, or a single part with a declared type, is
    // a structure the walker can judge: no text part in it means no preview.
    let structured = if top.content_type.starts_with("multipart/") {
        top.boundary.is_some()
    } else {
        !top.content_type.is_empty()
    };
    let Some((part, body)) = probe_text(top, probe, 0) else {
        return if structured {
            Walk::NoText
        } else {
            Walk::Unknown
        };
    };
    let raw = match part.encoding.as_str() {
        "quoted-printable" => decode_quoted_printable(body),
        "base64" => match decode_base64_prefix(body) {
            Some(bytes) => bytes,
            None => return Walk::Unknown,
        },
        _ => body.to_vec(),
    };
    let text = decode_charset(&raw, part.charset.as_deref());
    let result = if part.content_type == "text/html" || text.trim_start().starts_with('<') {
        snippet(None, Some(Cow::Owned(text)))
    } else {
        snippet(Some(Cow::Owned(text)), None)
    };
    let declared = matches!(part.encoding.as_str(), "quoted-printable" | "base64");
    if result.trim().is_empty()
        || snippet_has_mime_junk(&result)
        || (!declared && snippet_looks_encoded(&result))
    {
        // Undeclared encodings are left to the older heuristics.
        return Walk::Unknown;
    }
    Walk::Text(result)
}

/// Whether a snippet reads as text. Random bytes shown as Latin-1 have
/// control characters, replacement characters or a high share of characters
/// from U+0080 to U+00FF; real text has none or few.
fn snippet_is_plausible_text(s: &str) -> bool {
    let mut total = 0usize;
    let mut high = 0usize;
    for ch in s.chars() {
        if ch == '\u{fffd}' || (ch.is_control() && !ch.is_whitespace()) {
            return false;
        }
        if ch.is_whitespace() {
            continue;
        }
        total += 1;
        if ('\u{80}'..='\u{ff}').contains(&ch) {
            high += 1;
        }
    }
    total < 4 || high * 100 <= total * 35
}

/// The snippet when it reads as text, else nothing: a preview is never raw
/// bytes (T-744).
fn plausible_snippet(snippet: String) -> String {
    if snippet_is_plausible_text(&snippet) {
        snippet
    } else {
        String::new()
    }
}

/// MIME structure that leaked into a snippet: a boundary line or part headers.
fn snippet_has_mime_junk(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.contains("------=_part")
        || lower.contains("content-type:")
        || lower.contains("content-transfer-encoding:")
        || lower.trim_start().starts_with("--=")
        || lower.contains("this is a multi-part message in mime format")
}

/// Windows-1252 bytes 0x80..=0x9F as the characters a UTF-8 text read as
/// Windows-1252 shows ("We\u{e2}\u{20ac}\u{2122}ve").
const CP1252_HIGH: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
];

/// Repairs UTF-8 that was read as Windows-1252 or Latin-1 somewhere on its
/// way ("Weâ€™ve" becomes "We’ve"). Only a text made entirely of characters
/// those charsets can hold, with a typical mojibake pair, and whose bytes are
/// valid UTF-8 is changed; anything else stays as it is.
fn repair_mojibake(s: &str) -> String {
    if !(s.contains("\u{e2}\u{20ac}") || s.contains('\u{c3}') || s.contains('\u{c2}')) {
        return s.to_owned();
    }
    let mut bytes = Vec::with_capacity(s.len());
    for ch in s.chars() {
        let code = u32::from(ch);
        if code < 0x80 || (0xa0..=0xff).contains(&code) {
            bytes.push(code as u8);
        } else if let Some(index) = CP1252_HIGH.iter().position(|c| *c == ch) {
            bytes.push(0x80 + index as u8);
        } else {
            return s.to_owned();
        }
    }
    match utf8_prefix(&bytes) {
        Some(fixed) if fixed.chars().count() < s.chars().count() => fixed,
        _ => s.to_owned(),
    }
}

fn has_qp_escape(s: &str) -> bool {
    s.as_bytes()
        .windows(3)
        .any(|w| w[0] == b'=' && w[1].is_ascii_hexdigit() && w[2].is_ascii_hexdigit())
}

fn looks_like_base64_token(token: &str) -> bool {
    let clean = token.trim_end_matches('.');
    clean.len() >= 20
        && clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        && clean.bytes().any(|b| b.is_ascii_uppercase())
        && (clean.bytes().any(|b| b.is_ascii_lowercase())
            || clean.bytes().any(|b| b.is_ascii_digit()))
}

/// A snippet that is nothing but base64: every word is made of base64
/// characters and most of the text sits in long base64-looking words.
fn snippet_is_base64_run(s: &str) -> bool {
    let mut total = 0usize;
    let mut long = 0usize;
    for token in s.split_whitespace() {
        if !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        {
            return false;
        }
        total += token.len();
        if looks_like_base64_token(token) {
            long += token.len();
        }
    }
    long > 0 && long * 2 >= total
}

fn snippet_looks_encoded(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return true;
    }
    if has_qp_escape(trimmed) {
        return true;
    }
    trimmed.split_whitespace().any(looks_like_base64_token)
}

fn decode_quoted_printable(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'=' {
            if i + 2 < input.len() && input[i + 1] == b'\r' && input[i + 2] == b'\n' {
                i += 3;
                continue;
            }
            if i + 1 < input.len() && input[i + 1] == b'\n' {
                i += 2;
                continue;
            }
            if i + 2 < input.len() {
                if let Ok(hex) = std::str::from_utf8(&input[i + 1..i + 3]) {
                    if let Ok(byte) = u8::from_str_radix(hex, 16) {
                        out.push(byte);
                        i += 3;
                        continue;
                    }
                }
            } else {
                // Truncated `=` escape at the end of a 1024-byte probe.
                break;
            }
        }
        out.push(input[i]);
        i += 1;
    }
    out
}

fn decode_base64_prefix(input: &[u8]) -> Option<Vec<u8>> {
    use base64::Engine as _;
    let filtered: Vec<u8> = input
        .iter()
        .copied()
        .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        .collect();
    let aligned = filtered.len() - (filtered.len() % 4);
    if aligned < 4 {
        return None;
    }
    base64::engine::general_purpose::STANDARD
        .decode(&filtered[..aligned])
        .ok()
}

fn decode_probe_snippet(header: &[u8], probe: &[u8]) -> Option<String> {
    let probe = &probe[..probe.len().min(2048)];
    let probe_text = String::from_utf8_lossy(probe);
    let header_text = String::from_utf8_lossy(header);

    // Find the first part body inside `probe` if it contains MIME part headers.
    let (part_headers, body_slice) = if probe_text.trim_start().starts_with("--")
        || probe_text
            .to_ascii_lowercase()
            .contains("content-transfer-encoding:")
    {
        if let Some(pos) = probe.windows(4).position(|w| w == b"\r\n\r\n") {
            (&probe[..pos], &probe[pos + 4..])
        } else if let Some(pos) = probe.windows(2).position(|w| w == b"\n\n") {
            (&probe[..pos], &probe[pos + 2..])
        } else {
            (&[][..], probe)
        }
    } else {
        (&[][..], probe)
    };

    let part_hdr_lower = String::from_utf8_lossy(part_headers).to_ascii_lowercase();
    if part_hdr_lower.contains("content-disposition: attachment")
        || part_hdr_lower
            .split("content-type:")
            .nth(1)
            .map(str::trim_start)
            .is_some_and(|ty| {
                !ty.is_empty() && !ty.starts_with("text/") && !ty.starts_with("multipart/")
            })
    {
        return None;
    }
    let top_hdr_lower = header_text.to_ascii_lowercase();
    let hdr_source = if part_hdr_lower.contains("content-transfer-encoding:") {
        &part_hdr_lower
    } else {
        &top_hdr_lower
    };

    let says_qp = hdr_source.contains("quoted-printable");
    let says_b64 = hdr_source.contains("base64");
    let is_qp = says_qp || (!says_b64 && has_qp_escape(&probe_text));
    let is_b64 = says_b64 || (!is_qp && snippet_looks_encoded(probe_text.trim()));

    let decoded_bytes = if is_qp {
        decode_quoted_printable(body_slice)
    } else if is_b64 {
        decode_base64_prefix(body_slice)?
    } else {
        return None;
    };
    let decoded = match String::from_utf8(decoded_bytes) {
        Ok(utf8) => utf8,
        // Decoded base64 that is not UTF-8 is a file, not text (T-744); a
        // character cut by the probe's end is dropped.
        Err(err) if !is_qp => utf8_prefix(err.as_bytes())?,
        Err(err) => err.into_bytes().into_iter().map(char::from).collect(),
    };
    let is_html = part_hdr_lower.contains("text/html")
        || (!part_hdr_lower.contains("text/plain") && top_hdr_lower.contains("text/html"))
        || decoded.trim_start().starts_with('<');
    let result = if is_html {
        snippet(None, Some(Cow::Owned(decoded)))
    } else {
        snippet(Some(Cow::Owned(decoded)), None)
    };
    (!result.is_empty()).then_some(result)
}

/// Strips what a file system or a shell would treat specially.
#[must_use]
pub fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let mut name = cap(trimmed, 120).0;
    if name.is_empty() {
        return "attachment".to_owned();
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        name.insert(0, '_');
    }
    name
}

/// A picture type the reader may show in the body for a `cid:` reference.
pub(crate) fn is_safe_inline_image(ctype: &str) -> bool {
    matches!(
        ctype,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp"
    )
}

fn part_content_type(part: &mail_parser::MessagePart<'_>) -> String {
    part.content_type()
        .map(|c| match c.subtype() {
            Some(sub) => format!("{}/{}", c.ctype(), sub).to_ascii_lowercase(),
            None => c.ctype().to_ascii_lowercase(),
        })
        .filter(|ct| ct.len() <= 127 && !ct.chars().any(|c| c.is_control() || c.is_whitespace()))
        .unwrap_or_else(|| "application/octet-stream".to_owned())
}

fn attachment_info(index: usize, part: &mail_parser::MessagePart<'_>) -> AttachmentInfo {
    let content_type = part_content_type(part);
    let filename = sanitize_filename(part.attachment_name().unwrap_or(""));
    let content_id = part
        .content_id()
        .map(|id| clean_line(id.trim_matches(|c| c == '<' || c == '>'), 256))
        .filter(|id| !id.is_empty());
    let inline = part
        .content_disposition()
        .is_some_and(|d| d.ctype().eq_ignore_ascii_case("inline"))
        || content_id.is_some();
    let method = part
        .content_type()
        .and_then(|c| c.attribute("method"))
        .map(|m| m.trim().to_ascii_uppercase())
        .filter(|m| !m.is_empty() && m.len() <= 16 && m.chars().all(|c| c.is_ascii_alphabetic()));
    AttachmentInfo {
        part: u32::try_from(index).unwrap_or(u32::MAX),
        filename,
        content_type,
        size: u32::try_from(part.len()).unwrap_or(u32::MAX),
        content_id,
        inline,
        method,
    }
}

fn part_bytes<'a>(part: &'a mail_parser::MessagePart<'_>) -> &'a [u8] {
    match &part.body {
        PartType::Binary(bytes) | PartType::InlineBinary(bytes) => bytes,
        PartType::Text(text) | PartType::Html(text) => text.as_bytes(),
        PartType::Message(message) => message.raw_message(),
        PartType::Multipart(_) => &[],
    }
}

/// Parses a whole message for reading.
pub fn parse_message(raw: &[u8]) -> Result<MessageBody> {
    if raw.len() > MAX_MESSAGE_BYTES {
        return Err(MailError::TooLarge);
    }
    let message = MessageParser::default()
        .parse(raw)
        .ok_or(MailError::Protocol)?;
    if message.parts.len() > MAX_PARTS {
        return Err(MailError::TooLarge);
    }
    let mut header = header_from(&message, true);
    header.size = u32::try_from(raw.len()).unwrap_or(u32::MAX);
    let mut truncated = false;
    let text = message.body_text(0).map(|body| {
        let (kept, cut) = cap(&body, MAX_BODY_TEXT_BYTES);
        truncated |= cut;
        kept
    });
    let html = message.body_html(0).map(|body| {
        let (kept, cut) = cap(&body, MAX_BODY_TEXT_BYTES);
        truncated |= cut;
        kept
    });
    header.snippet = plausible_snippet(snippet(message.body_text(0), message.body_html(0)));
    let mut attachments = Vec::new();
    let mut inline_images = Vec::new();
    for (index, part) in message.attachments().enumerate().take(MAX_ATTACHMENTS) {
        let info = attachment_info(index, part);
        if let Some(id) = &info.content_id {
            if is_safe_inline_image(&info.content_type) && part.len() <= MAX_INLINE_BYTES {
                inline_images.push(InlineImage {
                    content_id: id.clone(),
                    content_type: info.content_type.clone(),
                    data: part_bytes(part).to_vec(),
                });
            }
        }
        attachments.push(info);
    }
    header.has_attachments = attachments.iter().any(|a| !a.inline) || header.has_attachments;
    Ok(MessageBody {
        header,
        reply_to: addresses(message.reply_to()),
        text,
        html,
        truncated,
        attachments,
        inline_images,
        security: None,
    })
}

/// Extracts one attachment's decoded bytes.
pub fn attachment_bytes(raw: &[u8], part: u32) -> Result<(AttachmentInfo, Vec<u8>)> {
    if raw.len() > MAX_MESSAGE_BYTES {
        return Err(MailError::TooLarge);
    }
    let message = MessageParser::default()
        .parse(raw)
        .ok_or(MailError::Protocol)?;
    if message.parts.len() > MAX_PARTS {
        return Err(MailError::TooLarge);
    }
    let index = usize::try_from(part).map_err(|_| MailError::InvalidInput)?;
    if index >= MAX_ATTACHMENTS {
        return Err(MailError::NotFound);
    }
    let found = message.attachment(part).ok_or(MailError::NotFound)?;
    if found.len() > crate::limits::MAX_ATTACHMENT_BYTES {
        return Err(MailError::TooLarge);
    }
    Ok((attachment_info(index, found), part_bytes(found).to_vec()))
}

/// The decoded bytes of every calendar part of `raw` (`text/calendar`,
/// `application/ics` or an `.ics` name, inline or attached), at most
/// [`crate::limits::MAX_INVITATION_PARTS`] of them, each at most
/// [`crate::limits::MAX_INVITATION_BYTES`]. Unlike [`attachment_bytes`] this
/// does not depend on a part number, which differs between the server's
/// BODYSTRUCTURE and this parser (T-749).
#[must_use]
pub fn calendar_parts(raw: &[u8]) -> Vec<Vec<u8>> {
    if raw.len() > MAX_MESSAGE_BYTES {
        return Vec::new();
    }
    let Some(message) = MessageParser::default().parse(raw) else {
        return Vec::new();
    };
    if message.parts.len() > MAX_PARTS {
        return Vec::new();
    }
    message
        .parts
        .iter()
        .enumerate()
        .filter(|(_, part)| !matches!(part.body, PartType::Multipart(_)))
        .filter(|(index, part)| attachment_info(*index, part).is_calendar())
        .map(|(_, part)| part_bytes(part).to_vec())
        .take(crate::limits::MAX_INVITATION_PARTS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &[u8] = include_bytes!("../tests/fixtures/plain.eml");
    const MULTIPART: &[u8] = include_bytes!("../tests/fixtures/multipart.eml");
    const HOSTILE: &[u8] = include_bytes!("../tests/fixtures/hostile.eml");

    #[test]
    fn parses_a_plain_message_with_encoded_headers() {
        let body = parse_message(PLAIN).unwrap();
        assert_eq!(body.header.subject, "Grüße aus Köln");
        assert_eq!(body.header.from[0].email, "ann@example.com");
        assert_eq!(body.header.from[0].name.as_deref(), Some("Ann Beispiel"));
        assert_eq!(body.header.to.len(), 2);
        assert_eq!(body.header.cc[0].email, "cc@example.com");
        assert_eq!(body.header.message_id.as_deref(), Some("m1@example.com"));
        assert_eq!(body.header.in_reply_to.as_deref(), Some("m0@example.com"));
        assert_eq!(
            body.header.references,
            ["m-1@example.com", "m0@example.com"]
        );
        assert_eq!(body.header.date, Some(1_731_499_200));
        assert!(body.text.as_deref().unwrap().contains("schöne Grüße"));
        assert!(body.attachments.is_empty());
        assert!(!body.header.has_attachments);
        assert!(body.header.snippet.starts_with("Hallo Bob"));
    }

    #[test]
    fn parses_multipart_with_html_attachment_and_inline_image() {
        let body = parse_message(MULTIPART).unwrap();
        assert!(body.text.as_deref().unwrap().contains("plain version"));
        assert!(body
            .html
            .as_deref()
            .unwrap()
            .contains("cid:logo@example.com"));
        let files: Vec<_> = body.attachments.iter().filter(|a| !a.inline).collect();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].filename, "report.pdf");
        assert_eq!(files[0].content_type, "application/pdf");
        assert_eq!(files[0].size, 8);
        assert!(body.header.has_attachments);
        assert_eq!(body.inline_images.len(), 1);
        assert_eq!(body.inline_images[0].content_id, "logo@example.com");
        assert_eq!(body.inline_images[0].content_type, "image/png");
        let (info, bytes) = attachment_bytes(MULTIPART, files[0].part).unwrap();
        assert_eq!(info.filename, "report.pdf");
        assert_eq!(bytes, b"%PDF-1.4");
        assert_eq!(
            attachment_bytes(MULTIPART, 99).unwrap_err(),
            MailError::NotFound
        );
    }

    #[test]
    fn hostile_headers_and_names_are_neutralised() {
        let body = parse_message(HOSTILE).unwrap();
        assert!(!body.header.subject.chars().any(char::is_control));
        let file = &body.attachments[0];
        assert!(!file.filename.contains(['/', '\\', ':']));
        assert!(!file.filename.starts_with('.'));
        assert_eq!(sanitize_filename("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(sanitize_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("  ..  "), "attachment");
        assert_eq!(sanitize_filename(&"a".repeat(500)).len(), 120);
    }

    #[test]
    fn enforces_size_and_text_caps() {
        let huge = vec![b'x'; MAX_MESSAGE_BYTES + 1];
        assert_eq!(parse_message(&huge), Err(MailError::TooLarge));
        let mut big = b"Subject: big\r\nContent-Type: text/plain\r\n\r\n".to_vec();
        big.extend(std::iter::repeat_n(b'a', MAX_BODY_TEXT_BYTES + 10));
        let body = parse_message(&big).unwrap();
        assert!(body.truncated);
        assert_eq!(body.text.unwrap().len(), MAX_BODY_TEXT_BYTES);
        assert!(parse_message(b"").is_err());
    }

    #[test]
    fn list_header_gets_a_snippet_from_the_probe_and_ignores_oversize_headers() {
        let header = b"From: Ann <ann@example.com>\r\nSubject: Hi\r\nDate: Wed, 13 Nov 2024 12:00:00 +0000\r\n\r\n";
        let parsed = parse_list_header(header, Some(b"Hello   there\r\nworld")).unwrap();
        assert_eq!(parsed.subject, "Hi");
        assert_eq!(parsed.snippet, "Hello there world");
        let mut oversized = b"Subject: s\r\n".to_vec();
        oversized.extend(std::iter::repeat_n(b'X', MAX_HEADER_BYTES * 2));
        assert!(parse_list_header(&oversized, None).is_ok());
    }

    #[test]
    fn html_only_snippets_drop_tags_scripts_and_styles() {
        let header = b"Subject: h\r\nContent-Type: text/html\r\n\r\n";
        let parsed = parse_list_header(
            header,
            Some(b"<style>p{}</style><p>Hello <b>bold</b></p><script>evil()</script>end"),
        )
        .unwrap();
        assert_eq!(parsed.snippet, "Hello bold end");
    }

    #[test]
    fn truncated_multipart_quoted_printable_and_base64_snippets_decode() {
        let header = b"Subject: Test\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=\"b1\"\r\n\r\n";
        let qp_probe = b"--b1\r\nContent-Type: text/plain; charset=\"utf-8\"\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nVielen Dank f=C3=BCr deinen Einkauf=0ASicherheitshinweis=3D";
        let qp_parsed = parse_list_header(header, Some(qp_probe)).unwrap();
        assert_eq!(
            qp_parsed.snippet,
            "Vielen Dank für deinen Einkauf Sicherheitshinweis="
        );

        let b64_probe = b"--b1\r\nContent-Type: text/plain; charset=\"utf-8\"\r\nContent-Transfer-Encoding: base64\r\n\r\nICBIaSBSZXluYW4sDQoNCkhlbGxv";
        let b64_parsed = parse_list_header(header, Some(b64_probe)).unwrap();
        assert_eq!(b64_parsed.snippet, "Hi Reynan, Hello");

        // Headerless QP, inline CSS blocks, and raw base64 probes.
        let qp_no_hdr = parse_list_header(
            b"Subject: Test\r\n\r\n",
            Some(b"Hallo Zusammen, =20 hat au=DFer Karsten"),
        )
        .unwrap();
        assert_eq!(qp_no_hdr.snippet, "Hallo Zusammen, hat außer Karsten");

        let css_parsed = parse_list_header(
            b"Subject: Test\r\nContent-Type: text/html\r\n\r\n",
            Some(b"Dear User: a { text-decoration: none; color: red; } Welcome"),
        )
        .unwrap();
        assert_eq!(css_parsed.snippet, "Dear User: Welcome");

        let raw_b64 = parse_list_header(
            b"Subject: Test\r\n\r\n",
            Some(b"RGVhciBKb2huLCBwbGVhc2UgcmV2aWV3IHRoaXM="),
        )
        .unwrap();
        assert_eq!(raw_b64.snippet, "Dear John, please review this");
    }

    #[test]
    fn multipart_probes_never_show_boundaries_or_part_headers() {
        // 7bit parts: the boundary and part headers stayed in the snippet (T-715).
        let header = b"Subject: T\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative;\r\n boundary=\"----=_Part_123_456.789\"\r\n\r\n";
        let probe = b"------=_Part_123_456.789\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: 7bit\r\n\r\nYour order has shipped.\r\n------=_Part_123_456.789\r\nContent-Type: text/html; charset=UTF-8\r\n\r\n<p>Your order";
        let parsed = parse_list_header(header, Some(probe)).unwrap();
        assert_eq!(parsed.snippet, "Your order has shipped.");

        // Nested mixed > alternative, html only, preamble text first.
        let header = b"Subject: T\r\nContent-Type: multipart/mixed; boundary=outer\r\n\r\n";
        let probe = b"This is a multi-part message in MIME format.\r\n--outer\r\nContent-Type: multipart/alternative; boundary=\"inner\"\r\n\r\n--inner\r\nContent-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n<div style=3D\"x\">Hello <b>Ann</b></div>";
        let parsed = parse_list_header(header, Some(probe)).unwrap();
        assert_eq!(parsed.snippet, "Hello Ann");

        // A probe cut inside the part headers shows nothing rather than headers.
        let header = b"Subject: T\r\nContent-Type: multipart/alternative; boundary=b\r\n\r\n";
        let probe = b"--b\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Enc";
        let parsed = parse_list_header(header, Some(probe)).unwrap();
        assert!(
            !snippet_has_mime_junk(&parsed.snippet),
            "{}",
            parsed.snippet
        );
    }

    #[test]
    fn a_character_cut_by_the_probe_end_does_not_turn_the_snippet_into_mojibake() {
        let header = b"Subject: T\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n";
        let mut probe = "We\u{2019}ve updated our terms \u{2014} gr\u{fc}\u{df}e"
            .as_bytes()
            .to_vec();
        probe.extend_from_slice(&"\u{2019}".as_bytes()[..2]);
        let parsed = parse_list_header(header, Some(&probe)).unwrap();
        assert_eq!(
            parsed.snippet,
            "We\u{2019}ve updated our terms \u{2014} gr\u{fc}\u{df}e"
        );
    }

    #[test]
    fn declared_charsets_are_decoded_and_utf8_read_as_latin1_is_repaired() {
        let header = b"Subject: T\r\nContent-Type: text/plain; charset=iso-8859-1\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n";
        let parsed = parse_list_header(header, Some(b"Gr=FC=DFe aus K=F6ln")).unwrap();
        assert_eq!(parsed.snippet, "Gr\u{fc}\u{df}e aus K\u{f6}ln");

        assert_eq!(
            repair_mojibake("We\u{e2}\u{20ac}\u{2122}ve got news for M\u{c3}\u{bc}ller"),
            "We\u{2122}ve got news for M\u{fc}ller".replace('\u{2122}', "\u{2019}")
        );
        // Real Latin-1 text with an accent stays as it is.
        assert_eq!(
            repair_mojibake("Caf\u{e9} \u{c0} la carte"),
            "Caf\u{e9} \u{c0} la carte"
        );
        assert_eq!(repair_mojibake("plain text"), "plain text");
    }

    /// Bytes that are not text in any charset, as base64 in 76-column lines.
    fn binary_base64(len: u32) -> String {
        use base64::Engine as _;
        let bytes: Vec<u8> = (0..len)
            .map(|i| u8::try_from((i * 167 + 91) % 256).unwrap())
            .collect();
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        encoded
            .as_bytes()
            .chunks(76)
            .map(|line| String::from_utf8_lossy(line).into_owned())
            .collect::<Vec<_>>()
            .join("\r\n")
    }

    const MIXED_HEADER: &[u8] =
        b"Subject: multi host sim run\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"mx\"\r\n\r\n";

    #[test]
    fn a_base64_attachment_before_the_text_is_never_the_snippet() {
        // T-744: the attachment came first and its bytes were shown as text.
        let probe = format!(
            "--mx\r\nContent-Type: application/zip; name=\"sim.zip\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             Content-Disposition: attachment; filename=\"sim.zip\"\r\n\r\n{}\r\n\
             --mx\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSim run finished.\r\n--mx--\r\n",
            binary_base64(60)
        );
        let parsed = parse_list_header(MIXED_HEADER, Some(probe.as_bytes())).unwrap();
        assert_eq!(parsed.snippet, "Sim run finished.");
    }

    #[test]
    fn a_text_part_marked_attachment_is_not_a_snippet_source() {
        let probe = "--mx\r\nContent-Type: text/plain; charset=utf-8\r\n\
             Content-Disposition: attachment; filename=\"run.log\"\r\n\r\nlog line one\r\n\
             --mx\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nThe body.\r\n--mx--\r\n";
        let parsed = parse_list_header(MIXED_HEADER, Some(probe.as_bytes())).unwrap();
        assert_eq!(parsed.snippet, "The body.");
    }

    #[test]
    fn a_message_with_only_attachments_has_an_empty_snippet() {
        let probe = format!(
            "--mx\r\nContent-Type: application/octet-stream\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n{}\r\n--mx--\r\n",
            binary_base64(90)
        );
        let parsed = parse_list_header(MIXED_HEADER, Some(probe.as_bytes())).unwrap();
        assert_eq!(parsed.snippet, "");

        // A single part that is a file, not multipart.
        let header = b"Subject: s\r\nContent-Type: application/gzip\r\nContent-Transfer-Encoding: base64\r\n\r\n";
        let parsed = parse_list_header(header, Some(binary_base64(90).as_bytes())).unwrap();
        assert_eq!(parsed.snippet, "");

        // Headers that do not say what the body is, with part headers of a file.
        let probe = format!(
            "--mx\r\nContent-Type: image/png\r\nContent-Transfer-Encoding: base64\r\n\r\n{}",
            binary_base64(90)
        );
        let parsed = parse_list_header(b"Subject: s\r\n\r\n", Some(probe.as_bytes())).unwrap();
        assert_eq!(parsed.snippet, "");
    }

    #[test]
    fn a_probe_cut_inside_an_attachment_has_an_empty_snippet() {
        for cut in [1000, 1001, 1002, 1003] {
            let mut probe = format!(
                "--mx\r\nContent-Type: application/zip\r\nContent-Transfer-Encoding: base64\r\n\r\n{}",
                binary_base64(2000)
            )
            .into_bytes();
            probe.truncate(cut);
            let parsed = parse_list_header(MIXED_HEADER, Some(&probe)).unwrap();
            assert_eq!(parsed.snippet, "", "cut at {cut}");
        }
    }

    #[test]
    fn binary_that_reaches_a_snippet_is_dropped_not_shown() {
        // Raw base64 of non-text bytes with no headers to say what it is.
        let parsed =
            parse_list_header(b"Subject: s\r\n\r\n", Some(binary_base64(120).as_bytes())).unwrap();
        assert_eq!(parsed.snippet, "");

        // A declared text part whose base64 holds bytes that are not text.
        let header = b"Subject: s\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n";
        let parsed = parse_list_header(header, Some(binary_base64(120).as_bytes())).unwrap();
        assert_eq!(parsed.snippet, "");

        assert!(!snippet_is_plausible_text(
            "\u{fd}\u{aa}i\u{b3}\u{fb}-j\u{b7} mt\u{da}\u{bf}?I0#>\u{db}]6\u{d3}N\u{d1}\u{f3}\u{fb}"
        ));
        assert!(!snippet_is_plausible_text("text with \u{0}\u{1} control"));
        assert!(!snippet_is_plausible_text("broken \u{fffd} text"));
        assert!(snippet_is_plausible_text("Gr\u{fc}\u{df}e aus K\u{f6}ln"));
        assert!(snippet_is_plausible_text(
            "Caf\u{e9} \u{c0} la carte, na\u{ef}ve"
        ));
        assert!(snippet_is_plausible_text(""));
    }

    const ICS: &str = "BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nUID:u1\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn invite_mail(parts: &str) -> Vec<u8> {
        format!(
            "From: Org <org@example.com>\r\nTo: me@example.com\r\nSubject: Invitation: Plan\r\n\
             MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"outer\"\r\n\r\n{parts}--outer--\r\n"
        )
        .into_bytes()
    }

    #[test]
    fn a_text_calendar_alternative_is_found_with_its_method() {
        let raw = invite_mail(&format!(
            "--outer\r\nContent-Type: multipart/alternative; boundary=\"alt\"\r\n\r\n\
             --alt\r\nContent-Type: text/plain\r\n\r\nYou are invited.\r\n\
             --alt\r\nContent-Type: text/calendar; charset=utf-8; method=request\r\n\r\n{ICS}\
             --alt--\r\n"
        ));
        let body = parse_message(&raw).unwrap();
        let parts = body.invitation_parts();
        assert_eq!(parts.len(), 1, "{:?}", body.attachments);
        assert_eq!(parts[0].method.as_deref(), Some("REQUEST"));
        assert_eq!(
            body.text.as_deref().map(str::trim),
            Some("You are invited.")
        );
        let (_, bytes) = attachment_bytes(&raw, parts[0].part).unwrap();
        assert!(String::from_utf8(bytes).unwrap().contains("METHOD:REQUEST"));
    }

    #[test]
    fn an_ics_attachment_is_found_by_name_or_type_and_others_are_not() {
        let raw = invite_mail(&format!(
            "--outer\r\nContent-Type: text/plain\r\n\r\nSee attached.\r\n\
             --outer\r\nContent-Type: application/octet-stream; name=\"invite.ICS\"\r\n\
             Content-Disposition: attachment; filename=\"invite.ICS\"\r\n\r\n{ICS}\
             --outer\r\nContent-Type: application/ics\r\nContent-Disposition: attachment\r\n\r\n{ICS}\
             --outer\r\nContent-Type: application/pdf; name=\"plan.pdf\"\r\n\
             Content-Disposition: attachment; filename=\"plan.pdf\"\r\n\r\n%PDF\r\n"
        ));
        let body = parse_message(&raw).unwrap();
        let parts = body.invitation_parts();
        assert_eq!(parts.len(), 2, "{:?}", body.attachments);
        assert!(parts.iter().all(|p| p.method.is_none()));
        assert!(body.attachments.iter().any(|a| a.filename == "plan.pdf"));
        assert!(!body
            .attachments
            .iter()
            .find(|a| a.filename == "plan.pdf")
            .unwrap()
            .is_calendar());
    }

    #[test]
    fn calendar_parts_finds_the_inline_and_the_attached_invitation_of_a_google_mail() {
        // Google's shape: the calendar is the third alternative and again an
        // attached invite.ics; IMAP numbers them 1 and 2, this parser does
        // not count the inline one as an attachment (T-749).
        let raw = b"From: owner@gmail.com\r\n\
To: me@example.org\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"m\"\r\n\
\r\n\
--m\r\n\
Content-Type: multipart/alternative; boundary=\"a\"\r\n\
\r\n\
--a\r\n\
Content-Type: text/plain\r\n\
\r\n\
Hello\r\n\
--a\r\n\
Content-Type: text/html\r\n\
\r\n\
<p>Hello</p>\r\n\
--a\r\n\
Content-Type: text/calendar; charset=\"UTF-8\"; method=REQUEST\r\n\
\r\n\
BEGIN:VCALENDAR\r\n\
X-WHICH:inline\r\n\
END:VCALENDAR\r\n\
--a--\r\n\
--m\r\n\
Content-Type: application/ics; name=\"invite.ics\"\r\n\
Content-Disposition: attachment; filename=\"invite.ics\"\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
QkVHSU46VkNBTEVOREFSDQpYLVdISUNIOmF0dGFjaGVkDQpFTkQ6VkNBTEVOREFSDQo=\r\n\
--m--\r\n";
        let parts = calendar_parts(raw);
        assert_eq!(parts.len(), 2);
        assert!(String::from_utf8_lossy(&parts[0]).contains("X-WHICH:inline"));
        assert!(String::from_utf8_lossy(&parts[1]).contains("X-WHICH:attached"));
        assert!(calendar_parts(PLAIN).is_empty());
        assert!(calendar_parts(b"not a message").is_empty());
    }

    #[test]
    fn calendar_parts_are_bounded_in_number_size_and_method_text() {
        let many: String = (0..8)
            .map(|n| {
                format!(
                    "--outer\r\nContent-Type: text/calendar; method=REQUEST\r\n\
                     Content-Disposition: attachment; filename=\"i{n}.ics\"\r\n\r\n{ICS}"
                )
            })
            .collect();
        let body = parse_message(&invite_mail(&many)).unwrap();
        assert_eq!(
            body.invitation_parts().len(),
            crate::limits::MAX_INVITATION_PARTS
        );
        let junk = invite_mail(&format!(
            "--outer\r\nContent-Type: text/calendar; method=\"RE QUEST;x\"\r\n\
             Content-Disposition: attachment; filename=\"a.ics\"\r\n\r\n{ICS}"
        ));
        let part = &parse_message(&junk).unwrap().attachments[0];
        assert_eq!(part.method, None);
        let big = AttachmentInfo {
            part: 0,
            filename: "x.ics".into(),
            content_type: "text/calendar".into(),
            size: u32::try_from(crate::limits::MAX_INVITATION_BYTES).unwrap() + 1,
            content_id: None,
            inline: false,
            method: None,
        };
        assert!(!big.is_calendar());
        assert!(AttachmentInfo { size: 10, ..big }.is_calendar());
    }
}
