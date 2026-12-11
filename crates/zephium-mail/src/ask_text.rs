//! The only text of a mail the AI is allowed to see (T-500, `docs/fork-mail-ai.md`).
//!
//! A pure function: the caller hands in the few fields it may use, and gets one
//! bounded plain-text block back. Nothing here reads a server, a file or the
//! network. The block is **untrusted data**: whatever a mail says, including
//! text that looks like an instruction, passes through unchanged and is framed
//! as data by the caller. What can never appear in it: Bcc, attachment names,
//! remote image addresses, `cid:` references, raw source.

/// Longest body text of one message, in bytes.
pub const MAX_BODY_BYTES: usize = 24 * 1024;
/// Header lines of the other messages of a conversation.
pub const MAX_THREAD_HEADERS: usize = 20;
/// Header lines of a selection of conversations.
pub const MAX_SELECTION_HEADERS: usize = 50;
/// One header field, in characters.
const MAX_FIELD_CHARS: usize = 200;

/// What the person asked the AI to look at.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AskScope {
    /// The open message.
    Message,
    /// The open conversation: its first message in full, headers of the rest.
    Thread,
    /// Several chosen rows: headers only.
    Selection,
}

/// The fields of one message the AI may see. There is deliberately no field
/// for Bcc, attachments, images or raw source.
#[derive(Clone, Debug, Default)]
pub struct AskMessage {
    /// The sender as shown ("Name <address>").
    pub from: String,
    /// The subject.
    pub subject: String,
    /// The date as shown.
    pub date: String,
    /// The plain text part, when the message has one.
    pub text: Option<String>,
    /// The HTML part, used only when there is no usable plain text part.
    pub html: Option<String>,
}

/// Builds the bounded text for `scope` from `messages` (the open message
/// first). An empty list gives an empty string.
pub fn build(scope: AskScope, messages: &[AskMessage]) -> String {
    let Some(first) = messages.first() else {
        return String::new();
    };
    match scope {
        AskScope::Message => full(first),
        AskScope::Thread => {
            let mut out = full(first);
            let rest: Vec<&AskMessage> = messages.iter().skip(1).take(MAX_THREAD_HEADERS).collect();
            if !rest.is_empty() {
                out.push_str("\nOther messages in this conversation:\n");
                push_headers(&mut out, rest);
            }
            out
        }
        AskScope::Selection => {
            let mut out = String::from("Selected messages:\n");
            push_headers(
                &mut out,
                messages.iter().take(MAX_SELECTION_HEADERS).collect(),
            );
            out
        }
    }
}

fn push_headers(out: &mut String, messages: Vec<&AskMessage>) {
    let lines: Vec<String> = messages
        .into_iter()
        .map(|message| {
            format!(
                "{} | {} | {}",
                field(&message.from),
                field(&message.subject),
                field(&message.date)
            )
        })
        .collect();
    out.push_str(&lines.join("\n"));
}

fn full(message: &AskMessage) -> String {
    let body = body_text(message);
    let mut out = format!(
        "From: {}\nSubject: {}\nDate: {}\n",
        field(&message.from),
        field(&message.subject),
        field(&message.date)
    );
    if !body.is_empty() {
        out.push('\n');
        out.push_str(&body);
        out.push('\n');
    }
    out
}

/// One header field: one line, no control characters, bounded.
fn field(value: &str) -> String {
    let line: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let squeezed = line.split_whitespace().collect::<Vec<_>>().join(" ");
    squeezed.chars().take(MAX_FIELD_CHARS).collect()
}

fn body_text(message: &AskMessage) -> String {
    let source = match (&message.text, &message.html) {
        (Some(text), _) if !text.trim().is_empty() => text.clone(),
        (_, Some(html)) => html_to_text(html),
        _ => String::new(),
    };
    cut(&tidy(&source), MAX_BODY_BYTES)
}

/// Line breaks kept, other control characters removed, runs of blank lines
/// shortened, line ends trimmed.
fn tidy(source: &str) -> String {
    let normalised = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(normalised.len());
    let mut blank = 0;
    for line in normalised.split('\n') {
        let line: String = line
            .chars()
            .map(|c| if c == '\t' { ' ' } else { c })
            .filter(|c| !c.is_control())
            .collect();
        let line = line.trim_end();
        if line.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_owned()
}

/// At most `limit` bytes, never inside a character.
fn cut(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

/// Markup reduced to its text: tags, comments, `head`, `style` and `script`
/// dropped (so no image address or `cid:` reference survives), a few tags
/// become line breaks, entities decoded. Not a sanitiser: the result is only
/// ever plain text.
pub fn html_to_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len().min(2 * MAX_BODY_BYTES));
    let mut i = 0;
    while i < bytes.len() && out.len() < 4 * MAX_BODY_BYTES {
        if bytes[i] != b'<' {
            let ch = html[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if lower[i..].starts_with("<!--") {
            i = match lower[i + 4..].find("-->") {
                Some(at) => i + 4 + at + 3,
                None => bytes.len(),
            };
            continue;
        }
        let hidden = ["head", "style", "script"]
            .into_iter()
            .find(|name| is_tag(&lower[i..], name));
        if let Some(name) = hidden {
            let close = format!("</{name}");
            i = match lower[i..].find(&close) {
                Some(at) => skip_tag(&lower, i + at),
                None => bytes.len(),
            };
            continue;
        }
        let end = skip_tag(&lower, i);
        match tag_name(&lower[i + 1..end]) {
            "br" | "p" | "div" | "li" | "tr" | "table" | "blockquote" | "h1" | "h2" | "h3"
            | "h4" | "h5" | "h6" | "hr" | "ul" | "ol" => out.push('\n'),
            "td" | "th" => out.push(' '),
            _ => {}
        }
        i = end;
    }
    decode_entities(&out)
}

/// True when `rest` starts an opening tag named `name`.
fn is_tag(rest: &str, name: &str) -> bool {
    rest.strip_prefix('<')
        .and_then(|after| after.strip_prefix(name))
        .is_some_and(|after| {
            after
                .chars()
                .next()
                .is_none_or(|c| c == '>' || c == '/' || c.is_whitespace())
        })
}

/// The index just after the `>` that ends the tag starting at `start`, or the
/// end of the text.
fn skip_tag(lower: &str, start: usize) -> usize {
    let mut quote: Option<u8> = None;
    for (offset, byte) in lower.as_bytes()[start..].iter().enumerate() {
        match (quote, *byte) {
            (Some(q), b) if b == q => quote = None,
            (None, b'"') | (None, b'\'') => quote = Some(*byte),
            (None, b'>') => return start + offset + 1,
            _ => {}
        }
    }
    lower.len()
}

fn tag_name(inside: &str) -> &str {
    let inside = inside.trim_start_matches('/');
    let end = inside
        .find(|c: char| c == '>' || c == '/' || c.is_whitespace())
        .unwrap_or(inside.len());
    &inside[..end]
}

/// The common named references and numeric ones; anything else stays as typed.
fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest
            .find(';')
            .filter(|end| *end <= 10)
            .and_then(|end| entity(&rest[1..end]).map(|ch| (ch, end)));
        match decoded {
            Some((ch, end)) => {
                out.push(ch);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    match name.to_ascii_lowercase().as_str() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let digits = name.strip_prefix('#')?;
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => digits.parse::<u32>().ok()?,
            };
            char::from_u32(code).filter(|c| *c != '\0')
        }
    }
}
