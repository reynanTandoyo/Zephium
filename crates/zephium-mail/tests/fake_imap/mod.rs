//! An in-process IMAP server over `tokio::io::duplex`, speaking just enough
//! of RFC 3501 for the engine's flows. No sockets, no real network.
#![allow(dead_code)]

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::Notify;
use zephium_mail::error::Result;
use zephium_mail::model::Endpoint;
use zephium_mail::transport::{BoxStream, Connector};

pub const PASSWORD: &str = "secret";
/// The bearer token the fake accepts for `AUTHENTICATE XOAUTH2`.
pub const TOKEN: &str = "ya29.fake-token";

#[derive(Clone, Debug)]
pub struct Msg {
    pub uid: u32,
    pub flags: Vec<String>,
    pub raw: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct FolderData {
    pub name: String,
    pub wire: String,
    pub attrs: &'static str,
    pub msgs: Vec<Msg>,
    pub next_uid: u32,
}

impl FolderData {
    pub fn new(name: impl Into<String>, wire: impl Into<String>, attrs: &'static str) -> Self {
        Self {
            name: name.into(),
            wire: wire.into(),
            attrs,
            msgs: Vec::new(),
            next_uid: 1,
        }
    }
    pub fn add(&mut self, flags: &[&str], raw: &[u8]) -> u32 {
        let uid = self.next_uid;
        self.next_uid += 1;
        self.msgs.push(Msg {
            uid,
            flags: flags.iter().map(|f| (*f).to_owned()).collect(),
            raw: raw.to_vec(),
        });
        uid
    }
}

/// How the fake misbehaves on purpose.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Hostile {
    #[default]
    None,
    /// `LIST` never ends: an endless run of folder lines.
    EndlessList,
    /// `LIST` sends one line that never ends.
    EndlessLine,
    /// `UID FETCH` of headers never ends: an endless run of rows.
    EndlessRows,
    /// `RFC822.SIZE` says 100 bytes, then `BODY[]` is a literal of 64 MiB.
    LyingSize,
    /// `BODY[]` announces a literal of 512 MiB and never sends it.
    HugeAnnounce,
    /// `DELETE` of a folder that still holds messages answers `NO`.
    RefuseNonEmptyDelete,
    /// `UID SEARCH` lists its hits, then ends with a tagged `NO`.
    SearchNo,
    /// `UID SEARCH` lists its hits, then ends with a tagged `BAD`.
    SearchBad,
    /// The combined `LIST ... RETURN (STATUS ...)` also sends a `STATUS` for
    /// a folder it never listed.
    StatusForUnlisted,
    /// The combined `LIST ... RETURN (STATUS ...)` answers `BAD`; a plain
    /// `LIST` still works.
    RefuseListStatus,
    /// A `HEADER.FIELDS` fetch is answered with a section whose field list
    /// has no parentheses: not valid IMAP.
    MalformedHeaderFields,
}

#[derive(Default)]
pub struct State {
    pub hostile: Hostile,
    pub folders: Vec<FolderData>,
    pub log: Vec<String>,
    /// A command verb the server never answers.
    pub silent_on: Option<&'static str>,
    /// `UID SEARCH` is never answered while other commands are (T-777): a
    /// server whose text search takes far too long.
    pub silent_search: bool,
    /// Connections the client closed without a `LOGOUT`.
    pub dropped: usize,
    /// Answer SELECT/EXAMINE with a hostile NO.
    pub refuse_select: bool,
    /// A command verb (`CREATE`, `RENAME`, `DELETE`, `UID`, ...) the server
    /// answers `NO`.
    pub refuse_verb: Option<&'static str>,
    /// Optional artificial latency (ms) before each server answer.
    pub latency_ms: u64,
    /// Advertise `LIST-STATUS` and answer `LIST ... RETURN (STATUS ...)`.
    pub list_status: bool,
    /// Bytes sent in answer to `UID FETCH` commands.
    pub fetched_bytes: u64,
}

pub fn simple(from: &str, subject: &str, body: &str) -> Vec<u8> {
    format!(
        "From: {from}\r\nTo: me@example.com\r\nSubject: {subject}\r\nDate: Wed, 13 Nov 2024 12:00:00 +0000\r\nMessage-ID: <{subject}@fake>\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{body}\r\n"
    )
    .into_bytes()
}

pub fn standard_folders() -> Vec<FolderData> {
    vec![
        FolderData::new("INBOX", "INBOX", "\\HasNoChildren"),
        FolderData::new("Sent Items", "Sent Items", "\\HasNoChildren \\Sent"),
        FolderData::new("Entwürfe", "Entw&APw-rfe", "\\HasNoChildren"),
        FolderData::new("Trash", "Trash", "\\HasNoChildren \\Trash"),
        FolderData::new("Archive", "Archive", "\\HasNoChildren \\Archive"),
        FolderData::new("Projects", "Projects", "\\Noselect \\HasChildren"),
    ]
}

pub struct FakeConnector {
    pub state: Arc<Mutex<State>>,
    pub idle: Arc<Notify>,
    pub connects: AtomicUsize,
    /// Bumping this makes every live server task hang up.
    pub generation: Arc<AtomicU64>,
}

impl FakeConnector {
    pub fn new(folders: Vec<FolderData>) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(Mutex::new(State {
                folders,
                ..State::default()
            })),
            idle: Arc::new(Notify::new()),
            connects: AtomicUsize::new(0),
            generation: Arc::new(AtomicU64::new(0)),
        })
    }
    pub fn hang_up_all(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
    pub fn log(&self) -> Vec<String> {
        self.state.lock().unwrap().log.clone()
    }
    pub fn latency(&self, ms: u64) -> &Self {
        self.state.lock().unwrap().latency_ms = ms;
        self
    }
    pub fn connections(&self) -> usize {
        self.connects.load(Ordering::SeqCst)
    }
    /// Makes `UID SEARCH` go unanswered (T-777).
    pub fn stall_search(&self, on: bool) -> &Self {
        self.state.lock().unwrap().silent_search = on;
        self
    }
    /// Connections the client closed without a `LOGOUT`.
    pub fn dropped(&self) -> usize {
        self.state.lock().unwrap().dropped
    }
    /// Makes the server answer `NO` to every command with this verb.
    pub fn refuse(&self, verb: &'static str) -> &Self {
        self.state.lock().unwrap().refuse_verb = Some(verb);
        self
    }
    pub fn hostile(&self, mode: Hostile) -> &Self {
        self.state.lock().unwrap().hostile = mode;
        self
    }
    /// Makes the server advertise `LIST-STATUS` (RFC 5819) and answer the
    /// combined listing.
    pub fn list_status(&self, on: bool) -> &Self {
        self.state.lock().unwrap().list_status = on;
        self
    }
    /// Bytes sent so far in answer to `UID FETCH`.
    pub fn fetched_bytes(&self) -> u64 {
        self.state.lock().unwrap().fetched_bytes
    }
    /// The wire names the server lists now, in `LIST` order.
    pub fn wires(&self) -> Vec<String> {
        let state = self.state.lock().unwrap();
        state.folders.iter().map(|f| f.wire.clone()).collect()
    }
}

/// The delimiter the fake announces in every `LIST` line.
pub const DELIMITER: char = '/';

/// The mailbox arguments after the verb: quoted strings (with `\"` and `\\`
/// escapes) or atoms, as a client sends them.
fn args_of(rest: &str) -> Vec<String> {
    let tail = rest.split_once(' ').map_or("", |(_, tail)| tail);
    let mut out = Vec::new();
    let mut chars = tail.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c == ' ' {
            chars.next();
            continue;
        }
        let mut word = String::new();
        if c == '"' {
            chars.next();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => word.extend(chars.next()),
                    '"' => break,
                    c => word.push(c),
                }
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ' ' {
                    break;
                }
                word.push(c);
                chars.next();
            }
        }
        out.push(word);
    }
    out
}

fn is_inbox(wire: &str) -> bool {
    wire.eq_ignore_ascii_case("INBOX")
}

/// The untagged `STATUS` line for a folder, as a `STATUS` command or a
/// combined `LIST ... RETURN (STATUS ...)` sends it.
fn status_line(f: &FolderData) -> String {
    let unseen = f
        .msgs
        .iter()
        .filter(|m| !m.flags.iter().any(|x| x == "\\Seen"))
        .count();
    format!(
        "* STATUS \"{}\" (MESSAGES {} UNSEEN {unseen} UIDNEXT {} UIDVALIDITY 7 HIGHESTMODSEQ 42)\r\n",
        f.wire,
        f.msgs.len(),
        f.next_uid
    )
}

fn display_name(wire: &str) -> String {
    zephium_mail::utf7::decode(wire).unwrap_or_else(|| wire.to_owned())
}

/// `CREATE`, `RENAME` and `DELETE` against the folder list, as a server
/// answers them: `Ok` with the text for a tagged `OK`, `Err` with the text for
/// a tagged `NO`.
fn change_folders(
    state: &mut State,
    verb: &str,
    args: &[String],
) -> std::result::Result<&'static str, &'static str> {
    if state.refuse_verb.is_some_and(|v| v == verb) {
        return Err("[CANNOT] SERVER-SECRET-TEXT refused");
    }
    let exists = |state: &State, wire: &str| state.folders.iter().any(|f| f.wire == wire);
    match verb {
        "CREATE" => {
            let wire = args.first().map_or("", |w| w.trim_end_matches(DELIMITER));
            if wire.is_empty() || is_inbox(wire) || exists(state, wire) {
                return Err("[ALREADYEXISTS] SERVER-SECRET-TEXT exists");
            }
            state
                .folders
                .push(FolderData::new(display_name(wire), wire, "\\HasNoChildren"));
            Ok("created")
        }
        "RENAME" => {
            let (Some(from), Some(to)) = (args.first(), args.get(1)) else {
                return Err("SERVER-SECRET-TEXT bad arguments");
            };
            if is_inbox(from) || !exists(state, from) {
                return Err("[NONEXISTENT] SERVER-SECRET-TEXT no such mailbox");
            }
            if to.is_empty() || is_inbox(to) || exists(state, to) {
                return Err("[ALREADYEXISTS] SERVER-SECRET-TEXT exists");
            }
            let below = format!("{from}{DELIMITER}");
            for folder in &mut state.folders {
                let renamed = if folder.wire == *from {
                    to.clone()
                } else if let Some(child) = folder.wire.strip_prefix(&below) {
                    format!("{to}{DELIMITER}{child}")
                } else {
                    continue;
                };
                folder.name = display_name(&renamed);
                folder.wire = renamed;
            }
            Ok("renamed")
        }
        "DELETE" => {
            let wire = args.first().map_or("", String::as_str);
            let Some(at) = state.folders.iter().position(|f| f.wire == wire) else {
                return Err("[NONEXISTENT] SERVER-SECRET-TEXT no such mailbox");
            };
            if is_inbox(wire) {
                return Err("[CANNOT] SERVER-SECRET-TEXT inbox stays");
            }
            if state.hostile == Hostile::RefuseNonEmptyDelete && !state.folders[at].msgs.is_empty()
            {
                return Err("[INUSE] SERVER-SECRET-TEXT folder not empty");
            }
            state.folders.remove(at);
            Ok("deleted")
        }
        _ => Err("SERVER-SECRET-TEXT unknown"),
    }
}

impl Connector for FakeConnector {
    fn connect<'a>(&'a self, _endpoint: &'a Endpoint) -> BoxFuture<'a, Result<BoxStream>> {
        Box::pin(async move {
            self.connects.fetch_add(1, Ordering::SeqCst);
            let (client, server) = tokio::io::duplex(1 << 20);
            let generation = self.generation.load(Ordering::SeqCst);
            tokio::spawn(serve(
                server,
                self.state.clone(),
                self.idle.clone(),
                self.generation.clone(),
                generation,
            ));
            Ok(Box::new(client) as BoxStream)
        })
    }
}

fn hostile_now(state: &Mutex<State>) -> Hostile {
    state.lock().unwrap().hostile
}

fn uids_of(set: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for part in set.split(',') {
        if let Some((a, b)) = part.split_once(':') {
            let (a, b): (u32, u32) = (a.parse().unwrap_or(1), b.parse().unwrap_or(u32::MAX));
            out.extend(a..=b.min(a + 10_000));
        } else if let Ok(n) = part.parse() {
            out.push(n);
        }
    }
    out
}

fn unquote(text: &str) -> String {
    text.trim()
        .trim_matches('"')
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
}

fn find_folder<'a>(state: &'a mut State, wire: &str) -> Option<&'a mut FolderData> {
    let wire = unquote(wire);
    state.folders.iter_mut().find(|f| f.wire == wire)
}

/// The field names between `HEADER.FIELDS (` and `)`, upper-cased.
fn header_field_list(args: &str) -> Option<Vec<String>> {
    let upper = args.to_ascii_uppercase();
    let start = upper.find("HEADER.FIELDS (")? + "HEADER.FIELDS (".len();
    let end = upper[start..].find(')')? + start;
    Some(
        upper[start..end]
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
    )
}

/// The header lines (with their folded continuations) whose name is in
/// `fields`, followed by the blank line, as `BODY[HEADER.FIELDS (...)]`.
fn only_fields(head: &[u8], fields: &[String]) -> Vec<u8> {
    let text = String::from_utf8_lossy(head);
    let mut out = String::new();
    let mut keep = false;
    for line in text.split("\r\n") {
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if keep {
                out.push_str(line);
                out.push_str("\r\n");
            }
            continue;
        }
        let name = line
            .split(':')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        keep = fields.contains(&name);
        if keep {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out.push_str("\r\n");
    out.into_bytes()
}

fn split_header(raw: &[u8]) -> (&[u8], &[u8]) {
    let at = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map_or(raw.len(), |p| p + 4);
    raw.split_at(at)
}

async fn serve(
    io: DuplexStream,
    state: Arc<Mutex<State>>,
    idle: Arc<Notify>,
    generation: Arc<AtomicU64>,
    born: u64,
) {
    let (reader, mut w) = tokio::io::split(io);
    let mut r = BufReader::new(reader);
    let initial_delay = state.lock().unwrap().latency_ms;
    if initial_delay > 0 {
        tokio::time::sleep(std::time::Duration::from_millis(initial_delay)).await;
    }
    let _ = w.write_all(b"* OK fake ready\r\n").await;
    let mut selected: Option<String> = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).await.unwrap_or(0) == 0 {
            state.lock().unwrap().dropped += 1;
            return;
        }
        let delay = state.lock().unwrap().latency_ms;
        if delay > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        }
        if generation.load(Ordering::SeqCst) != born {
            return;
        }
        let line = line.trim_end().to_owned();
        let (tag, rest) = line.split_once(' ').unwrap_or((&line, ""));
        let verb = rest.split(' ').next().unwrap_or("").to_ascii_uppercase();
        let logged = if verb == "LOGIN" || verb == "AUTHENTICATE" {
            format!("{verb} <redacted>")
        } else {
            rest.to_owned()
        };
        let (silent, refused) = {
            let mut s = state.lock().unwrap();
            s.log.push(logged);
            (
                s.silent_on.is_some_and(|v| v == verb)
                    || (s.silent_search
                        && verb == "UID"
                        && rest.to_ascii_uppercase().contains(" SEARCH ")
                        // A UID-range lookup (list paging, T-972) is cheap even
                        // on a server whose text search is slow.
                        && !rest.to_ascii_uppercase().contains(" SEARCH UID ")),
                s.refuse_verb.is_some_and(|v| v == verb),
            )
        };
        if silent {
            continue;
        }
        if refused {
            let no = format!("{tag} NO [CANNOT] SERVER-SECRET-TEXT refused\r\n");
            if w.write_all(no.as_bytes()).await.is_err() {
                return;
            }
            continue;
        }
        let mut out: Vec<u8> = Vec::new();
        let ok = |out: &mut Vec<u8>, text: &str| {
            out.extend_from_slice(format!("{tag} OK {text}\r\n").as_bytes())
        };
        match verb.as_str() {
            "CAPABILITY" => {
                let extra = if state.lock().unwrap().list_status {
                    " LIST-STATUS"
                } else {
                    ""
                };
                out.extend_from_slice(
                    format!(
                        "* CAPABILITY IMAP4rev1 IDLE MOVE UIDPLUS CONDSTORE SPECIAL-USE{extra}\r\n"
                    )
                    .as_bytes(),
                );
                ok(&mut out, "done");
            }
            "LOGIN" => {
                let pass = rest.split(' ').nth(2).map(unquote).unwrap_or_default();
                if pass == PASSWORD {
                    ok(&mut out, "logged in");
                } else {
                    out.extend_from_slice(
                        format!("{tag} NO [AUTHENTICATIONFAILED] SERVER-SECRET-TEXT\r\n")
                            .as_bytes(),
                    );
                }
            }
            "AUTHENTICATE" => {
                // SASL: empty continuation, then one base64 line.
                let _ = w.write_all(b"+ \r\n").await;
                let mut answer = String::new();
                if r.read_line(&mut answer).await.unwrap_or(0) == 0 {
                    return;
                }
                use base64::Engine;
                let decoded = base64::engine::general_purpose::STANDARD
                    .decode(answer.trim())
                    .unwrap_or_default();
                let expected = format!("user=me\u{1}auth=Bearer {TOKEN}\u{1}\u{1}");
                if rest.to_ascii_uppercase().ends_with("XOAUTH2") && decoded == expected.as_bytes()
                {
                    ok(&mut out, "authenticated");
                } else {
                    out.extend_from_slice(
                        format!("{tag} NO [AUTHENTICATIONFAILED] SERVER-SECRET-TEXT\r\n")
                            .as_bytes(),
                    );
                }
            }
            "NOOP" => ok(&mut out, "done"),
            "LOGOUT" => {
                out.extend_from_slice(b"* BYE bye\r\n");
                ok(&mut out, "done");
                let _ = w.write_all(&out).await;
                return;
            }
            "LIST" if hostile_now(&state) == Hostile::EndlessList => {
                let mut n = 0u64;
                loop {
                    let line = format!("* LIST (\\HasNoChildren) \"/\" \"F{n}\"\r\n");
                    if w.write_all(line.as_bytes()).await.is_err() {
                        return;
                    }
                    n += 1;
                }
            }
            "LIST" if hostile_now(&state) == Hostile::EndlessLine => {
                if w.write_all(b"* LIST (").await.is_err() {
                    return;
                }
                let chunk = [b'x'; 8192];
                while w.write_all(&chunk).await.is_ok() {}
                return;
            }
            "LIST" => {
                let s = state.lock().unwrap();
                let combined =
                    s.list_status && rest.to_ascii_uppercase().contains("RETURN (STATUS");
                if combined && s.hostile == Hostile::RefuseListStatus {
                    out.extend_from_slice(
                        format!("{tag} BAD unknown return option\r\n").as_bytes(),
                    );
                } else {
                    for f in &s.folders {
                        out.extend_from_slice(
                            format!("* LIST ({}) \"/\" \"{}\"\r\n", f.attrs, f.wire).as_bytes(),
                        );
                        // RFC 5819: each selectable folder's STATUS follows its LIST line.
                        if combined && !f.attrs.contains("\\Noselect") {
                            out.extend_from_slice(status_line(f).as_bytes());
                        }
                    }
                    if combined && s.hostile == Hostile::StatusForUnlisted {
                        out.extend_from_slice(b"* STATUS \"Ghost\" (MESSAGES 1 UNSEEN 1)\r\n");
                    }
                    ok(&mut out, "done");
                }
            }
            "CREATE" | "RENAME" | "DELETE" => {
                let args = args_of(rest);
                let mut s = state.lock().unwrap();
                match change_folders(&mut s, &verb, &args) {
                    Ok(text) => ok(&mut out, text),
                    Err(text) => out.extend_from_slice(format!("{tag} NO {text}\r\n").as_bytes()),
                }
            }
            "STATUS" => {
                // The quoted name may hold spaces ("[Gmail]/Sent Mail").
                let name = args_of(rest).into_iter().next().unwrap_or_default();
                let mut s = state.lock().unwrap();
                match find_folder(&mut s, &name) {
                    Some(f) => {
                        out.extend_from_slice(status_line(f).as_bytes());
                        ok(&mut out, "done");
                    }
                    None => out.extend_from_slice(format!("{tag} NO nope\r\n").as_bytes()),
                }
            }
            "SELECT" | "EXAMINE" => {
                let name = rest.split(' ').nth(1).unwrap_or("");
                let mut s = state.lock().unwrap();
                if s.refuse_select {
                    out.extend_from_slice(
                        format!("{tag} NO SERVER-SECRET-TEXT mailbox on fire\r\n").as_bytes(),
                    );
                } else if let Some(f) = find_folder(&mut s, name) {
                    selected = Some(f.wire.to_owned());
                    out.extend_from_slice(
                        format!(
                            "* {} EXISTS\r\n* 0 RECENT\r\n* OK [UIDVALIDITY 7] ok\r\n* OK [UIDNEXT {}] ok\r\n* FLAGS (\\Seen \\Flagged \\Deleted \\Draft \\Answered)\r\n{tag} OK [READ-WRITE] done\r\n",
                            f.msgs.len(), f.next_uid
                        )
                        .as_bytes(),
                    );
                } else {
                    out.extend_from_slice(format!("{tag} NO no such mailbox\r\n").as_bytes());
                }
            }
            "UID"
                if rest.to_ascii_uppercase().contains("FETCH") && {
                    let hostile = hostile_now(&state);
                    (hostile == Hostile::EndlessRows && rest.contains("BODY.PEEK[HEADER"))
                        || (hostile == Hostile::LyingSize && rest.contains("BODY.PEEK[]"))
                        || (hostile == Hostile::HugeAnnounce && rest.contains("BODY.PEEK[]"))
                } =>
            {
                if hostile_now(&state) == Hostile::HugeAnnounce {
                    // Announces 512 MiB and then sends nothing at all.
                    let _ = w
                        .write_all(b"* 1 FETCH (UID 1 BODY[] {536870912}\r\n")
                        .await;
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                    return;
                }
                if hostile_now(&state) == Hostile::EndlessRows {
                    let mut n = 0u64;
                    loop {
                        n += 1;
                        let row = format!("* {n} FETCH (UID {n} FLAGS (\\Seen))\r\n");
                        if w.write_all(row.as_bytes()).await.is_err() {
                            return;
                        }
                    }
                }
                // LyingSize: a literal of 64 MiB for a message "of 100 bytes".
                let total = 64usize << 20;
                let head = format!("* 1 FETCH (UID 1 BODY[] {{{total}}}\r\n");
                if w.write_all(head.as_bytes()).await.is_err() {
                    return;
                }
                let chunk = [b'a'; 65536];
                for _ in 0..(total / chunk.len()) {
                    if w.write_all(&chunk).await.is_err() {
                        return;
                    }
                }
                let _ = w.write_all(b")\r\n").await;
                continue;
            }
            "UID" => {
                let mut parts = rest.splitn(4, ' ');
                parts.next();
                let sub = parts.next().unwrap_or("").to_ascii_uppercase();
                let set = parts.next().unwrap_or("");
                let args = parts.next().unwrap_or("");
                let mut s = state.lock().unwrap();
                let wire = selected.clone().unwrap_or_default();
                match sub.as_str() {
                    "FETCH" => {
                        let uids = uids_of(set);
                        let malformed = s.hostile == Hostile::MalformedHeaderFields;
                        let f = find_folder(&mut s, &wire).expect("selected");
                        for (i, m) in f
                            .msgs
                            .iter()
                            .enumerate()
                            .filter(|(_, m)| uids.contains(&m.uid))
                        {
                            let flags = m.flags.join(" ");
                            if let Some(fields) = header_field_list(args) {
                                let (head, body) = split_header(&m.raw);
                                let body = &body[..body.len().min(1024)];
                                let head = only_fields(head, &fields);
                                let section = if malformed {
                                    "HEADER.FIELDS FROM".to_owned()
                                } else {
                                    format!("HEADER.FIELDS ({})", fields.join(" "))
                                };
                                out.extend_from_slice(format!("* {} FETCH (UID {} FLAGS ({flags}) RFC822.SIZE {} INTERNALDATE \"13-Nov-2024 12:00:00 +0000\" BODY[{section}] {{{}}}\r\n", i + 1, m.uid, m.raw.len(), head.len()).as_bytes());
                                out.extend_from_slice(&head);
                                out.extend_from_slice(
                                    format!(" BODY[TEXT]<0> {{{}}}\r\n", body.len()).as_bytes(),
                                );
                                out.extend_from_slice(body);
                                out.extend_from_slice(b")\r\n");
                            } else if args.contains("BODY.PEEK[HEADER]") {
                                let (head, body) = split_header(&m.raw);
                                let body = &body[..body.len().min(1024)];
                                out.extend_from_slice(format!("* {} FETCH (UID {} FLAGS ({flags}) RFC822.SIZE {} INTERNALDATE \"13-Nov-2024 12:00:00 +0000\" BODY[HEADER] {{{}}}\r\n", i + 1, m.uid, m.raw.len(), head.len()).as_bytes());
                                out.extend_from_slice(head);
                                out.extend_from_slice(
                                    format!(" BODY[TEXT]<0> {{{}}}\r\n", body.len()).as_bytes(),
                                );
                                out.extend_from_slice(body);
                                out.extend_from_slice(b")\r\n");
                            } else if args.contains("BODY.PEEK[]") {
                                out.extend_from_slice(
                                    format!(
                                        "* {} FETCH (UID {} BODY[] {{{}}}\r\n",
                                        i + 1,
                                        m.uid,
                                        m.raw.len()
                                    )
                                    .as_bytes(),
                                );
                                out.extend_from_slice(&m.raw);
                                out.extend_from_slice(b")\r\n");
                            } else {
                                out.extend_from_slice(
                                    format!(
                                        "* {} FETCH (UID {} RFC822.SIZE {})\r\n",
                                        i + 1,
                                        m.uid,
                                        m.raw.len()
                                    )
                                    .as_bytes(),
                                );
                            }
                        }
                        s.fetched_bytes += out.len() as u64;
                        ok(&mut out, "done");
                    }
                    "STORE" => {
                        let uids = uids_of(set);
                        let add = args.starts_with('+');
                        let flag = args
                            .split('(')
                            .nth(1)
                            .unwrap_or("")
                            .trim_end_matches(')')
                            .to_owned();
                        let f = find_folder(&mut s, &wire).expect("selected");
                        for m in f.msgs.iter_mut().filter(|m| uids.contains(&m.uid)) {
                            m.flags.retain(|x| *x != flag);
                            if add {
                                m.flags.push(flag.clone());
                            }
                        }
                        ok(&mut out, "done");
                    }
                    "MOVE" | "COPY" => {
                        let uids = uids_of(set);
                        let dest = unquote(args);
                        let moved: Vec<Msg> = {
                            let f = find_folder(&mut s, &wire).expect("selected");
                            let taken: Vec<Msg> = f
                                .msgs
                                .iter()
                                .filter(|m| uids.contains(&m.uid))
                                .cloned()
                                .collect();
                            if sub == "MOVE" {
                                f.msgs.retain(|m| !uids.contains(&m.uid));
                            }
                            taken
                        };
                        match find_folder(&mut s, &dest) {
                            Some(d) => {
                                for m in moved {
                                    d.add(
                                        &m.flags.iter().map(String::as_str).collect::<Vec<_>>(),
                                        &m.raw,
                                    );
                                }
                                ok(&mut out, "done");
                            }
                            None => out.extend_from_slice(
                                format!("{tag} NO [TRYCREATE] no dest\r\n").as_bytes(),
                            ),
                        }
                    }
                    "EXPUNGE" => {
                        let uids = uids_of(set);
                        let f = find_folder(&mut s, &wire).expect("selected");
                        f.msgs.retain(|m| {
                            !(uids.contains(&m.uid) && m.flags.iter().any(|x| x == "\\Deleted"))
                        });
                        ok(&mut out, "done");
                    }
                    "SEARCH" => {
                        let all = format!("{set} {args}");
                        let criteria = all.trim().to_ascii_uppercase();
                        let needle = {
                            let start = all.find('"').map_or(0, |p| p + 1);
                            let end = all[start..].find('"').map_or(all.len(), |p| p + start);
                            all[start..end].to_lowercase()
                        };
                        let f = find_folder(&mut s, &wire).expect("selected");
                        let hits: Vec<String> = f
                            .msgs
                            .iter()
                            .filter(|m| match criteria.as_str() {
                                "ALL" => true,
                                "UNSEEN" => !m.flags.iter().any(|x| x == "\\Seen"),
                                // T-972: list paging asks which UIDs of a range exist.
                                c if c.starts_with("UID ") => {
                                    let range = c["UID ".len()..].trim();
                                    let (low, high) = range.split_once(':').map_or_else(
                                        || {
                                            let n = range.parse().unwrap_or(0);
                                            (n, n)
                                        },
                                        |(a, b)| {
                                            (a.parse().unwrap_or(1), b.parse().unwrap_or(u32::MAX))
                                        },
                                    );
                                    (low.min(high)..=low.max(high)).contains(&m.uid)
                                }
                                c if c.starts_with("DRAFT ") => {
                                    m.flags.iter().any(|x| x == "\\Draft")
                                        && String::from_utf8_lossy(&m.raw)
                                            .to_lowercase()
                                            .contains(&needle)
                                }
                                _ => String::from_utf8_lossy(&m.raw)
                                    .to_lowercase()
                                    .contains(&needle),
                            })
                            .map(|m| m.uid.to_string())
                            .collect();
                        out.extend_from_slice(
                            format!("* SEARCH {}\r\n", hits.join(" ")).as_bytes(),
                        );
                        match s.hostile {
                            Hostile::SearchNo => out.extend_from_slice(
                                format!("{tag} NO [CANNOT] SERVER-SECRET-TEXT search refused\r\n")
                                    .as_bytes(),
                            ),
                            Hostile::SearchBad => out.extend_from_slice(
                                format!("{tag} BAD SERVER-SECRET-TEXT search not understood\r\n")
                                    .as_bytes(),
                            ),
                            _ => ok(&mut out, "done"),
                        }
                    }
                    _ => out.extend_from_slice(format!("{tag} BAD unknown\r\n").as_bytes()),
                }
            }
            "APPEND" => {
                // APPEND "Folder" [(flags)] {n}
                let size: usize = rest
                    .rsplit('{')
                    .next()
                    .unwrap_or("0")
                    .trim_end_matches('}')
                    .parse()
                    .unwrap_or(0);
                let name = rest
                    .split_once(' ')
                    .map_or("", |(_, tail)| tail)
                    .rsplit_once('"')
                    .map_or(String::new(), |(head, _)| format!("{head}\""));
                let flags: Vec<String> = rest
                    .split('(')
                    .nth(1)
                    .and_then(|x| x.split(')').next())
                    .map(|x| {
                        x.split(' ')
                            .filter(|f| !f.is_empty())
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let _ = w.write_all(b"+ go ahead\r\n").await;
                let mut raw = vec![0u8; size];
                if r.read_exact(&mut raw).await.is_err() {
                    return;
                }
                let mut crlf = String::new();
                let _ = r.read_line(&mut crlf).await;
                let mut s = state.lock().unwrap();
                match find_folder(&mut s, &name) {
                    Some(f) => {
                        f.add(&flags.iter().map(String::as_str).collect::<Vec<_>>(), &raw);
                        ok(&mut out, "appended");
                    }
                    None => out.extend_from_slice(
                        format!("{tag} NO [TRYCREATE] no such folder\r\n").as_bytes(),
                    ),
                }
            }
            "IDLE" => {
                let _ = w.write_all(b"+ idling\r\n").await;
                let mut done = String::new();
                tokio::select! {
                    _ = r.read_line(&mut done) => {}
                    () = idle.notified() => {
                        let _ = w.write_all(b"* 3 EXISTS\r\n").await;
                        let _ = r.read_line(&mut done).await;
                    }
                }
                ok(&mut out, "idle terminated");
            }
            _ => out.extend_from_slice(format!("{tag} BAD unknown command\r\n").as_bytes()),
        }
        if w.write_all(&out).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod folder_change_tests {
    use super::*;

    fn state() -> State {
        State {
            folders: standard_folders(),
            ..State::default()
        }
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn reads_quoted_and_atom_arguments() {
        assert_eq!(
            args_of(r#"RENAME "Sent Items" "A \"b\" c\\d""#),
            ["Sent Items", r#"A "b" c\d"#]
        );
        assert_eq!(args_of("DELETE Trash"), ["Trash"]);
        assert!(args_of("CREATE").is_empty());
    }

    #[test]
    fn create_adds_a_listed_folder_and_refuses_duplicates() {
        let mut s = state();
        assert!(change_folders(&mut s, "CREATE", &args(&["Projects/New"])).is_ok());
        assert!(s.folders.iter().any(|f| f.wire == "Projects/New"));
        assert!(change_folders(&mut s, "CREATE", &args(&["Projects/New"])).is_err());
        assert!(change_folders(&mut s, "CREATE", &args(&["inbox"])).is_err());
        assert!(change_folders(&mut s, "CREATE", &args(&[""])).is_err());
        assert!(change_folders(&mut s, "CREATE", &args(&["Entw&APw-rfe2"])).is_ok());
        let made = s
            .folders
            .iter()
            .find(|f| f.wire == "Entw&APw-rfe2")
            .unwrap();
        assert_eq!(made.name, "Entwürfe2");
    }

    #[test]
    fn rename_moves_children_and_refuses_bad_targets() {
        let mut s = state();
        change_folders(&mut s, "CREATE", &args(&["Projects/A"])).unwrap();
        change_folders(&mut s, "CREATE", &args(&["Projects/A/B"])).unwrap();
        change_folders(&mut s, "CREATE", &args(&["ProjectsX"])).unwrap();
        assert!(change_folders(&mut s, "RENAME", &args(&["Projects", "Work"])).is_ok());
        let wires: Vec<_> = s.folders.iter().map(|f| f.wire.as_str()).collect();
        assert!(wires.contains(&"Work"));
        assert!(wires.contains(&"Work/A"));
        assert!(wires.contains(&"Work/A/B"));
        assert!(
            wires.contains(&"ProjectsX"),
            "a sibling with the same prefix stays"
        );
        assert!(change_folders(&mut s, "RENAME", &args(&["Missing", "X"])).is_err());
        assert!(change_folders(&mut s, "RENAME", &args(&["Work", "Trash"])).is_err());
        assert!(change_folders(&mut s, "RENAME", &args(&["INBOX", "Old"])).is_err());
        assert!(change_folders(&mut s, "RENAME", &args(&["Work"])).is_err());
    }

    #[test]
    fn delete_removes_and_honours_the_hostile_switch() {
        let mut s = state();
        s.folders
            .iter_mut()
            .find(|f| f.wire == "Archive")
            .unwrap()
            .add(&[], b"x");
        assert!(change_folders(&mut s, "DELETE", &args(&["INBOX"])).is_err());
        assert!(change_folders(&mut s, "DELETE", &args(&["Missing"])).is_err());
        s.hostile = Hostile::RefuseNonEmptyDelete;
        assert!(change_folders(&mut s, "DELETE", &args(&["Archive"])).is_err());
        assert!(change_folders(&mut s, "DELETE", &args(&["Trash"])).is_ok());
        s.hostile = Hostile::None;
        assert!(change_folders(&mut s, "DELETE", &args(&["Archive"])).is_ok());
        assert!(!s
            .folders
            .iter()
            .any(|f| f.wire == "Archive" || f.wire == "Trash"));
    }

    #[test]
    fn a_refused_verb_answers_no_and_changes_nothing() {
        let mut s = state();
        s.refuse_verb = Some("CREATE");
        let before = s.folders.len();
        assert!(change_folders(&mut s, "CREATE", &args(&["New"])).is_err());
        assert_eq!(s.folders.len(), before);
        assert!(change_folders(&mut s, "DELETE", &args(&["Trash"])).is_ok());
    }
}
