//! Replies and forwards built from the original message (T-1082,
//! `docs/fork-mcp-server-plan.md`), for outside AI apps.
//!
//! Pure functions that follow `composeFor` of
//! `frame/src/domain/mail/compose.ts`: the app names a message and gives its own
//! text; recipients of a reply, the subject prefix, the thread headers and the
//! quoted text come from the original only. The result is always plain text
//! without attachments or Bcc. Nothing here reads a server, a file or a clock.

use crate::model::{Address, Draft, MessageHeader};

/// Most of the original's text that is quoted or forwarded, in bytes.
pub const MAX_QUOTED_BYTES: usize = 8 * 1024;
/// Most thread references kept, the newest ones.
pub const MAX_THREAD_REFERENCES: usize = 20;
/// Longest subject built here, in characters.
pub const MAX_SUBJECT_CHARS: usize = 200;
/// Most characters these builders add after the caller's own text: the quoted
/// text (`> ` at most triples it) and the lines above it.
pub const MAX_ADDED_CHARS: usize = 32 * 1024;
/// One header line of the forwarded block, in characters.
const MAX_LINE_CHARS: usize = 1000;
/// Stands where the original's text was cut.
const CUT_MARK: &str = "[...]";

/// Reply and forward prefixes in the common languages, as `baseSubject` of
/// `frame/src/domain/mail/thread.ts`.
const PREFIXES: [&str; 12] = [
    "re", "fw", "fwd", "aw", "wg", "sv", "vs", "r", "tr", "rv", "enc", "res",
];

/// The message that is answered or forwarded.
#[derive(Clone, Copy, Debug)]
pub struct Original<'a> {
    /// Its header fields.
    pub header: &'a MessageHeader,
    /// Its Reply-To addresses.
    pub reply_to: &'a [Address],
    /// Its text; `None` when it must not be quoted.
    pub text: Option<&'a str>,
    /// Its date as the person reads it; empty when unknown.
    pub date: &'a str,
}

/// A reply to `original` with `body` above the quoted text. With `all`, the
/// other recipients go to Cc, without `own_addresses` and without repeats.
#[must_use]
pub fn reply_draft(
    original: &Original<'_>,
    own_addresses: &[String],
    all: bool,
    body: &str,
) -> Draft {
    let header = original.header;
    let mine = |address: &Address| own_addresses.iter().any(|own| same(own, &address.email));
    let answer_to = if original.reply_to.is_empty() {
        header.from.as_slice()
    } else {
        original.reply_to
    };
    let mut to: Vec<Address> = answer_to
        .iter()
        .filter(|address| !mine(address))
        .cloned()
        .collect();
    if to.is_empty() {
        to = answer_to.to_vec();
    }
    let mut cc: Vec<Address> = Vec::new();
    if all {
        for address in header.to.iter().chain(&header.cc) {
            let known = to
                .iter()
                .chain(&cc)
                .any(|seen| same(&seen.email, &address.email));
            if !known && !mine(address) {
                cc.push(address.clone());
            }
        }
    }
    Draft {
        to,
        cc,
        subject: prefixed("Re", &header.subject),
        text: match original.text {
            Some(text) => joined(body, &quote(original, text)),
            None => body.to_owned(),
        },
        in_reply_to: usable_id(header),
        references: references(header),
        ..Draft::default()
    }
}

/// `original` passed on to `to` and `cc`, with `body` above it. Attachments
/// are not taken along.
#[must_use]
pub fn forward_draft(
    original: &Original<'_>,
    to: Vec<Address>,
    cc: Vec<Address>,
    body: &str,
) -> Draft {
    let header = original.header;
    let block = [
        "---------- Forwarded message ----------".to_owned(),
        line(&format!("From: {}", addresses(&header.from))),
        line(&format!("Date: {}", original.date)),
        line(&format!("Subject: {}", header.subject)),
        line(&format!("To: {}", addresses(&header.to))),
        String::new(),
        excerpt(original.text.unwrap_or_default()),
    ]
    .join("\n");
    Draft {
        to,
        cc,
        subject: prefixed("Fwd", &header.subject),
        text: joined(body, &format!("{block}\n")),
        references: references(header),
        ..Draft::default()
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The caller's text, a blank line, then the block from the original.
fn joined(body: &str, block: &str) -> String {
    let body = body.trim_end();
    if body.is_empty() {
        block.to_owned()
    } else {
        format!("{body}\n\n{block}")
    }
}

fn quote(original: &Original<'_>, text: &str) -> String {
    let who = original
        .header
        .from
        .first()
        .map(address)
        .unwrap_or_default();
    let attribution = [original.date, who.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let mut out = String::new();
    if !attribution.is_empty() {
        out.push_str(&line(&attribution));
        out.push_str(" wrote:\n");
    }
    for row in excerpt(text).split('\n') {
        out.push('>');
        if !row.is_empty() {
            out.push(' ');
            out.push_str(row);
        }
        out.push('\n');
    }
    out
}

/// The original's text with plain line breaks and no other control character
/// than a tab, cut at [`MAX_QUOTED_BYTES`] with a visible mark.
fn excerpt(text: &str) -> String {
    let clean: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
        .collect();
    let clean = clean.trim_end();
    if clean.len() <= MAX_QUOTED_BYTES {
        return clean.to_owned();
    }
    let mut end = MAX_QUOTED_BYTES;
    while !clean.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n{CUT_MARK}", clean[..end].trim_end())
}

/// One bounded line: header fields of the original never add lines.
fn line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_LINE_CHARS)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

fn address(address: &Address) -> String {
    match address.name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => {
            format!("{} <{}>", name.replace(['<', '>', '"'], ""), address.email)
        }
        _ => address.email.clone(),
    }
}

fn addresses(list: &[Address]) -> String {
    list.iter().map(address).collect::<Vec<_>>().join(", ")
}

/// The subject with exactly one prefix, on one line, bounded.
fn prefixed(prefix: &str, subject: &str) -> String {
    let base = match base_subject(subject) {
        "" => subject,
        base => base,
    };
    line(&format!("{prefix}: {base}"))
        .chars()
        .take(MAX_SUBJECT_CHARS)
        .collect()
}

fn base_subject(subject: &str) -> &str {
    let mut value = subject.trim();
    while let Some(rest) = without_prefix(value) {
        value = rest;
    }
    value
}

/// `value` after one `Re:`, `AW :` or `RE[2]:`; `None` when it has none.
fn without_prefix(value: &str) -> Option<&str> {
    let end = value.find(|c: char| !c.is_ascii_alphabetic())?;
    let (word, rest) = value.split_at(end);
    if !PREFIXES
        .iter()
        .any(|prefix| word.eq_ignore_ascii_case(prefix))
    {
        return None;
    }
    let mut rest = rest.trim_start();
    if let Some(counted) = rest.strip_prefix('[') {
        let (count, after) = counted.split_once(']')?;
        if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        rest = after.trim_start();
    }
    rest.strip_prefix(':').map(str::trim_start)
}

/// An id [`crate::smtp::compose`] accepts; others are left out, so a broken
/// header of the original never blocks the answer.
fn id_ok(id: &str) -> bool {
    (1..=998).contains(&id.len())
        && !id
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '<' | '>'))
}

fn usable_id(header: &MessageHeader) -> Option<String> {
    header.message_id.clone().filter(|id| id_ok(id))
}

fn references(header: &MessageHeader) -> Vec<String> {
    let mut ids: Vec<String> = header
        .references
        .iter()
        .filter(|id| id_ok(id))
        .cloned()
        .chain(usable_id(header))
        .collect();
    ids.drain(..ids.len().saturating_sub(MAX_THREAD_REFERENCES));
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Line one\r\n\r\nLine two";

    fn person(name: Option<&str>, email: &str) -> Address {
        Address {
            name: name.map(str::to_owned),
            email: email.to_owned(),
        }
    }

    fn header() -> MessageHeader {
        MessageHeader {
            subject: "Plan".into(),
            message_id: Some("m4@x".into()),
            references: vec!["m1@x".into()],
            from: vec![person(Some("Ann"), "ann@x.org")],
            to: vec![person(None, "me@example.com"), person(None, "bob@x.org")],
            cc: vec![person(None, "cy@x.org")],
            ..MessageHeader::default()
        }
    }

    fn original(header: &MessageHeader) -> Original<'_> {
        Original {
            header,
            reply_to: &[],
            text: Some(TEXT),
            date: "09.12.2026 21:36",
        }
    }

    fn own() -> Vec<String> {
        vec!["ME@example.com".into()]
    }

    fn emails(list: &[Address]) -> Vec<&str> {
        list.iter().map(|address| address.email.as_str()).collect()
    }

    #[test]
    fn reply_addresses_the_sender_quotes_the_text_and_threads_the_headers() {
        let header = header();
        let draft = reply_draft(&original(&header), &own(), false, "Yes.\n");
        assert_eq!(draft.to, vec![person(Some("Ann"), "ann@x.org")]);
        assert!(draft.cc.is_empty() && draft.bcc.is_empty());
        assert_eq!(draft.subject, "Re: Plan");
        assert_eq!(draft.in_reply_to.as_deref(), Some("m4@x"));
        assert_eq!(draft.references, ["m1@x", "m4@x"]);
        assert_eq!(
            draft.text,
            "Yes.\n\n09.12.2026 21:36, Ann <ann@x.org> wrote:\n> Line one\n>\n> Line two\n"
        );
        assert!(draft.html.is_none() && draft.attachments.is_empty());
    }

    #[test]
    fn reply_all_adds_the_others_once_and_never_an_own_address() {
        let mut header = header();
        header.cc.extend([
            person(None, "BOB@x.org"),
            person(None, "ann@x.org"),
            person(None, "alias@example.com"),
        ]);
        let mut own = own();
        own.push("alias@example.com".into());
        let draft = reply_draft(&original(&header), &own, true, "");
        assert_eq!(emails(&draft.to), ["ann@x.org"]);
        assert_eq!(emails(&draft.cc), ["bob@x.org", "cy@x.org"]);
    }

    #[test]
    fn a_reply_to_header_wins_and_replying_to_oneself_keeps_the_recipient() {
        let mut header = header();
        let list = [person(None, "list@x.org")];
        let with_reply_to = Original {
            reply_to: &list,
            ..original(&header)
        };
        let draft = reply_draft(&with_reply_to, &own(), false, "");
        assert_eq!(emails(&draft.to), ["list@x.org"]);
        header.from = vec![person(None, "me@example.com")];
        let draft = reply_draft(&original(&header), &own(), false, "");
        assert_eq!(emails(&draft.to), ["me@example.com"]);
    }

    #[test]
    fn forward_carries_the_original_with_its_headers() {
        let header = header();
        let to = vec![person(None, "dan@x.org")];
        let draft = forward_draft(&original(&header), to.clone(), Vec::new(), "See below");
        assert_eq!(draft.to, to);
        assert_eq!(draft.subject, "Fwd: Plan");
        assert_eq!(draft.in_reply_to, None);
        assert_eq!(draft.references, ["m1@x", "m4@x"]);
        assert_eq!(
            draft.text,
            "See below\n\n---------- Forwarded message ----------\n\
             From: Ann <ann@x.org>\nDate: 09.12.2026 21:36\nSubject: Plan\n\
             To: me@example.com, bob@x.org\n\nLine one\n\nLine two\n"
        );
    }

    #[test]
    fn subjects_get_one_prefix() {
        for (subject, wanted) in [
            ("Re: AW: Fwd: Hello", "Re: Hello"),
            ("WG: RE[2]: x", "Re: x"),
            ("re : x", "Re: x"),
            ("Reply to all", "Re: Reply to all"),
            ("Re[a]: x", "Re: Re[a]: x"),
            ("Plan\r\nBcc: a@b.c", "Re: Plan  Bcc: a@b.c"),
            ("", "Re:"),
        ] {
            assert_eq!(prefixed("Re", subject), wanted, "{subject:?}");
        }
        let long = prefixed("Fwd", &"ä".repeat(500));
        assert_eq!(long.chars().count(), MAX_SUBJECT_CHARS);
    }

    #[test]
    fn references_keep_the_newest_usable_ids() {
        let mut header = header();
        header.references = (0..32).map(|n| format!("r{n}@x")).collect();
        header.references.push("bad id".into());
        let ids = references(&header);
        assert_eq!(ids.len(), MAX_THREAD_REFERENCES);
        assert_eq!(ids.first().map(String::as_str), Some("r13@x"));
        assert_eq!(ids.last().map(String::as_str), Some("m4@x"));
        header.message_id = Some("bro ken".into());
        let draft = reply_draft(&original(&header), &own(), false, "");
        assert_eq!(draft.in_reply_to, None);
        assert_eq!(draft.references.last().map(String::as_str), Some("r31@x"));
    }

    #[test]
    fn long_text_is_cut_on_a_character_and_marked() {
        let header = header();
        let text = format!("a{}", "ä".repeat(MAX_QUOTED_BYTES));
        let long = Original {
            text: Some(&text),
            ..original(&header)
        };
        let reply = reply_draft(&long, &own(), false, "");
        assert!(reply.text.ends_with("ä\n> [...]\n"));
        assert!(reply.text.len() < MAX_QUOTED_BYTES + 200);
        let forward = forward_draft(&long, Vec::new(), Vec::new(), "");
        assert!(forward.text.ends_with("ä\n[...]\n"));
    }

    #[test]
    fn what_is_added_stays_within_its_bound() {
        let mut header = header();
        header.to = vec![person(Some(&"n".repeat(256)), "bob@x.org"); 200];
        let text = "a\n".repeat(MAX_QUOTED_BYTES);
        let long = Original {
            text: Some(&text),
            ..original(&header)
        };
        let reply = reply_draft(&long, &own(), false, "");
        let forward = forward_draft(&long, Vec::new(), Vec::new(), "");
        assert!(reply.text.chars().count() <= MAX_ADDED_CHARS);
        assert!(forward.text.chars().count() <= MAX_ADDED_CHARS);
    }

    #[test]
    fn a_reply_without_quotable_text_is_the_body_alone() {
        let header = header();
        let hidden = Original {
            text: None,
            ..original(&header)
        };
        assert_eq!(reply_draft(&hidden, &own(), false, "Yes.").text, "Yes.");
    }
}
