//! Live answer text from Claude Code's partial output (T-595, T-766).
//!
//! With `--include-partial-messages` Claude Code prints one JSON object per
//! line. The answer is structured output, `{"text": "...", "calls": [...]}`.
//! It arrives as `input_json_delta` fragments of the structured-output tool
//! call, or as `text_delta` fragments of a text block in which the model wrote
//! that same JSON itself (bare, in a code fence, or after a few words), and a
//! model may write it as text first and then give it again as the tool call.
//! Each content block is read on its own: JSON is read for its top-level
//! `"text"` string, plain text is taken as written up to an envelope that
//! starts inside it, and a block only yields what extends the text already
//! handed out, so the envelope itself is never shown and a block that repeats
//! the answer adds nothing. It is purely cosmetic: the final `result` event
//! stays the authority, anything not understood yields nothing, and no input
//! can make it panic or grow without bound. Pure, no I/O.

use serde_json::Value;

/// A line longer than this is ignored.
const MAX_LINE_BYTES: usize = 64 * 1024;
/// Streaming stops for good after this many bytes of deltas.
const MAX_STREAM_BYTES: usize = 512 * 1024;
/// If the `"text"` key is not found in this much JSON, streaming stops.
const MAX_KEY_SEARCH_BYTES: usize = 16 * 1024;
/// A code fence's first line, or what follows an opening brace before its
/// first key, longer than this does not start an answer envelope.
const MAX_OPENING_BYTES: usize = 64;
/// The key that opens an answer envelope.
const TEXT_KEY: &str = "\"text\"";

/// What a content block turned out to hold.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Form {
    /// Only blank space, or the start of a code fence, so far.
    #[default]
    Unknown,
    /// The structured answer as JSON.
    Json,
    /// Plain text.
    Prose,
}

/// The kind of delta a block is made of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    ToolJson,
    Text,
}

/// One content block of the reply, read on its own.
#[derive(Default)]
struct Source {
    /// The block's index in its message, when the lines name it.
    index: Option<u64>,
    kind: Option<Kind>,
    form: Form,
    /// A text block as written, while it is unknown or prose.
    raw: String,
    /// Offset in `raw` before which no envelope can start.
    scanned: usize,
    /// The partial JSON of the structured answer, from its opening brace.
    json: String,
    /// Byte offset in `json` just after the opening quote of the text value.
    text_start: Option<usize>,
    /// Byte offset in `json` up to which the text is decoded.
    decoded_to: usize,
    /// The text value was closed (or was malformed): nothing more to read.
    text_done: bool,
    /// The answer text this block holds so far.
    decoded: String,
    /// Leading bytes of `decoded` known to equal the text handed out.
    agreed: usize,
    /// It said something other than what was handed out: it yields no more.
    diverged: bool,
}

/// How a text block opens.
enum Opening {
    /// Not known yet.
    Wait,
    /// The answer JSON, from this byte offset.
    Json(usize),
    Prose,
}

/// Follows one answer as its partial lines arrive.
pub(crate) struct Live {
    /// Every part of the answer text already handed out.
    text: String,
    /// Bytes of deltas taken in, against [`MAX_STREAM_BYTES`].
    taken: usize,
    /// Streaming was given up (too long, or the key was not found).
    stopped: bool,
    /// Structured JSON was seen, so plain text is no longer shown.
    seen_json: bool,
    /// The content block being read.
    source: Source,
}

/// Whether `line` is one parsed event of the app's stream-json output (T-937):
/// a JSON object with a string `type`. Thinking, partial structured output and
/// every other frame are events; unreadable or oversized lines are not.
pub(crate) fn is_event(line: &str) -> bool {
    line.len() <= MAX_LINE_BYTES
        && line.contains("\"type\"")
        && serde_json::from_str::<Value>(line)
            .ok()
            .is_some_and(|value| value.get("type").is_some_and(Value::is_string))
}

impl Live {
    pub(crate) fn new() -> Self {
        Self {
            text: String::new(),
            taken: 0,
            stopped: false,
            seen_json: false,
            source: Source::default(),
        }
    }

    /// Takes one output line and returns the answer text that is new, if any.
    pub(crate) fn feed_line(&mut self, line: &str) -> Option<String> {
        if line.len() > MAX_LINE_BYTES {
            return None;
        }
        let value: Value = serde_json::from_str(line).ok()?;
        if value.get("type")?.as_str()? != "stream_event" {
            return None;
        }
        let event = value.get("event")?;
        match event.get("type")?.as_str()? {
            // A new message or block is a new source; what was handed out stays.
            "message_start" | "content_block_start" => {
                self.source = Source::default();
                return None;
            }
            "content_block_delta" => {}
            _ => return None,
        }
        let delta = event.get("delta")?;
        let (kind, piece) = match delta.get("type")?.as_str()? {
            "input_json_delta" => (Kind::ToolJson, delta.get("partial_json")?.as_str()?),
            "text_delta" => (Kind::Text, delta.get("text")?.as_str()?),
            _ => return None,
        };
        let index = event.get("index").and_then(Value::as_u64);
        let other_index = index.is_some() && self.source.index.is_some_and(|at| Some(at) != index);
        let other_kind = self.source.kind.is_some_and(|known| known != kind);
        if other_index || other_kind {
            self.source = Source::default();
        }
        self.source.index = self.source.index.or(index);
        self.source.kind = Some(kind);
        if piece.is_empty() || !self.admit(piece.len()) {
            return None;
        }
        match (kind, self.source.form) {
            (Kind::ToolJson, _) => {
                self.seen_json = true;
                self.source.form = Form::Json;
                self.source.json.push_str(piece);
            }
            (Kind::Text, Form::Json) => self.source.json.push_str(piece),
            (Kind::Text, Form::Unknown | Form::Prose) => {
                self.source.raw.push_str(piece);
                self.read_raw();
            }
        }
        if self.source.form == Form::Json {
            self.read_json();
        }
        self.emit()
    }

    /// The part of the final answer not yet handed out, when what was handed
    /// out is a prefix of it; otherwise nothing (a mismatch never re-emits,
    /// the page keeps what streamed).
    pub(crate) fn finish(&self, final_text: &str) -> String {
        final_text
            .strip_prefix(self.text.as_str())
            .unwrap_or_default()
            .to_owned()
    }

    /// Counts `bytes` of a delta; false once streaming is over for good.
    fn admit(&mut self, bytes: usize) -> bool {
        if self.stopped {
            return false;
        }
        if self.taken.saturating_add(bytes) > MAX_STREAM_BYTES {
            self.stopped = true;
            return false;
        }
        self.taken += bytes;
        true
    }

    /// Reads a text block: decides what it holds, then takes its prose.
    fn read_raw(&mut self) {
        if self.source.form == Form::Unknown {
            match opening(&self.source.raw) {
                Opening::Wait => {
                    if self.source.raw.len() > MAX_KEY_SEARCH_BYTES {
                        self.stopped = true;
                    }
                    return;
                }
                Opening::Json(at) => {
                    self.seen_json = true;
                    self.source.form = Form::Json;
                    self.source.json = self.source.raw.split_off(at);
                    self.source.raw.clear();
                    return;
                }
                Opening::Prose => self.source.form = Form::Prose,
            }
        }
        // Prose is shown as written, up to an answer envelope that starts
        // inside it; from that brace on the block is read as JSON. Prose
        // after structured JSON is never shown.
        let source = &mut self.source;
        let mut end = source.raw.len();
        while let Some(found) = source.raw[source.scanned..].find('{') {
            let at = source.scanned + found;
            let rest = &source.raw[at + 1..];
            let key = rest.trim_start();
            if key.starts_with(TEXT_KEY) {
                if !self.seen_json {
                    source
                        .decoded
                        .push_str(&source.raw[source.decoded.len()..at]);
                }
                source.json = source.raw.split_off(at);
                source.form = Form::Json;
                self.seen_json = true;
                return;
            }
            if TEXT_KEY.starts_with(key) && rest.len() <= MAX_OPENING_BYTES {
                // It may still become an envelope: hold the brace back.
                end = at;
                break;
            }
            source.scanned = at + 1;
        }
        if !self.seen_json {
            source
                .decoded
                .push_str(&source.raw[source.decoded.len()..end]);
        }
    }

    /// Reads the top-level text value of the block's JSON as far as it goes.
    fn read_json(&mut self) {
        let source = &mut self.source;
        if source.text_start.is_none() {
            let Some(start) = find_text_start(&source.json) else {
                if source.json.len() > MAX_KEY_SEARCH_BYTES {
                    self.stopped = true;
                }
                return;
            };
            source.text_start = Some(start);
            source.decoded_to = start;
        }
        if source.text_done {
            return;
        }
        let (fresh, to, done) = decode_string_from(&source.json, source.decoded_to);
        source.decoded_to = to;
        source.text_done = done;
        source.decoded.push_str(&fresh);
    }

    /// Hands out what the block adds to the text handed out so far, while it
    /// agrees with that text; a block that disagrees once yields no more.
    fn emit(&mut self) -> Option<String> {
        let source = &mut self.source;
        if self.stopped || source.diverged {
            return None;
        }
        let shared = source.decoded.len().min(self.text.len());
        if source.decoded.as_bytes()[source.agreed..shared]
            != self.text.as_bytes()[source.agreed..shared]
        {
            source.diverged = true;
            return None;
        }
        source.agreed = shared;
        let fresh = source
            .decoded
            .get(self.text.len()..)
            .filter(|fresh| !fresh.is_empty())?
            .to_owned();
        self.text.push_str(&fresh);
        source.agreed = self.text.len();
        Some(fresh)
    }
}

/// How a text block opens: JSON after blank space or a code fence's first
/// line, prose, or not known yet.
fn opening(raw: &str) -> Opening {
    let body = raw.trim_start();
    if body.is_empty() {
        return Opening::Wait;
    }
    if body.starts_with('{') {
        return Opening::Json(raw.len() - body.len());
    }
    if "```".starts_with(body) {
        return Opening::Wait;
    }
    let Some(fenced) = body.strip_prefix("```") else {
        return Opening::Prose;
    };
    let Some(line_end) = fenced.find('\n') else {
        return if fenced.len() > MAX_OPENING_BYTES {
            Opening::Prose
        } else {
            Opening::Wait
        };
    };
    let inner = fenced[line_end + 1..].trim_start();
    if inner.is_empty() {
        Opening::Wait
    } else if inner.starts_with('{') {
        Opening::Json(raw.len() - inner.len())
    } else {
        Opening::Prose
    }
}

/// The decoded value of the top-level `"text"` string of a partial JSON
/// object, as far as it has arrived. `None` when the key is not there yet,
/// is not a string, or the object is malformed before it. Only the tests read
/// a whole partial object at once; [`Live`] does the streaming.
#[cfg(test)]
pub(crate) fn extract_text(partial: &str) -> Option<String> {
    let start = find_text_start(partial)?;
    Some(decode_string_from(partial, start).0)
}

fn skip_ws(bytes: &[u8], mut at: usize) -> usize {
    while matches!(bytes.get(at), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        at += 1;
    }
    at
}

/// With `bytes[at]` an opening quote: the index after the closing quote, or
/// `None` while the string is incomplete.
fn skip_string(bytes: &[u8], at: usize) -> Option<usize> {
    let mut i = at + 1;
    loop {
        match bytes.get(i)? {
            b'"' => return Some(i + 1),
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
}

/// The index just after the value that starts at `at`, or `None` while it is
/// incomplete. Containers are skipped by depth, strings by quotes.
fn skip_value(bytes: &[u8], at: usize) -> Option<usize> {
    match bytes.get(at)? {
        b'"' => skip_string(bytes, at),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut i = at;
            loop {
                match bytes.get(i)? {
                    b'"' => {
                        i = skip_string(bytes, i)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        }
        _ => {
            // A number or literal ends at a delimiter that has arrived.
            let mut i = at;
            loop {
                if matches!(
                    bytes.get(i)?,
                    b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n'
                ) {
                    return Some(i);
                }
                i += 1;
            }
        }
    }
}

/// The byte offset just after the opening quote of the top-level `"text"`
/// value, walking only the keys of the outermost object.
fn find_text_start(partial: &str) -> Option<usize> {
    let bytes = partial.as_bytes();
    let mut i = skip_ws(bytes, 0);
    if *bytes.get(i)? != b'{' {
        return None;
    }
    i += 1;
    loop {
        i = skip_ws(bytes, i);
        if *bytes.get(i)? != b'"' {
            return None;
        }
        let key_end = skip_string(bytes, i)?;
        let key = partial.get(i + 1..key_end - 1)?;
        i = skip_ws(bytes, key_end);
        if *bytes.get(i)? != b':' {
            return None;
        }
        i = skip_ws(bytes, i + 1);
        if key == "text" {
            return (*bytes.get(i)? == b'"').then_some(i + 1);
        }
        i = skip_value(bytes, i)?;
        i = skip_ws(bytes, i);
        if *bytes.get(i)? != b',' {
            return None;
        }
        i += 1;
    }
}

fn hex4(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 4 {
        return None;
    }
    let mut value = 0u32;
    for byte in &bytes[..4] {
        value = value * 16 + (*byte as char).to_digit(16)?;
    }
    Some(value)
}

/// Decodes a JSON string body from byte offset `from` (a character boundary)
/// until its closing quote or the end of what has arrived. Returns the new
/// text, the offset to continue from (before any incomplete escape), and
/// whether the string ended or was malformed.
fn decode_string_from(json: &str, from: usize) -> (String, usize, bool) {
    let bytes = json.as_bytes();
    let mut out = String::new();
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return (out, i + 1, true),
            b'\\' => {
                let Some(&escape) = bytes.get(i + 1) else {
                    return (out, i, false);
                };
                let simple = match escape {
                    b'n' => Some('\n'),
                    b't' => Some('\t'),
                    b'r' => Some('\r'),
                    b'b' => Some('\u{8}'),
                    b'f' => Some('\u{c}'),
                    b'"' => Some('"'),
                    b'\\' => Some('\\'),
                    b'/' => Some('/'),
                    _ => None,
                };
                if let Some(c) = simple {
                    out.push(c);
                    i += 2;
                    continue;
                }
                if escape != b'u' {
                    // Not valid JSON: give up on this text.
                    return (out, i, true);
                }
                let rest = &bytes[i + 2..];
                if rest.len() < 4 {
                    return (out, i, false);
                }
                let Some(unit) = hex4(rest) else {
                    return (out, i, true);
                };
                match unit {
                    0xD800..=0xDBFF => {
                        // A high surrogate needs its `\uXXXX` partner.
                        let tail = &rest[4..];
                        if tail.len() < 6
                            && (tail.is_empty() || b"\\u".starts_with(&tail[..tail.len().min(2)]))
                        {
                            return (out, i, false);
                        }
                        let low = (tail.len() >= 6 && tail[0] == b'\\' && tail[1] == b'u')
                            .then(|| hex4(&tail[2..]))
                            .flatten()
                            .filter(|low| (0xDC00..=0xDFFF).contains(low));
                        match low {
                            Some(low) => {
                                let code = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                                i += 12;
                            }
                            None => {
                                out.push('\u{fffd}');
                                i += 6;
                            }
                        }
                    }
                    0xDC00..=0xDFFF => {
                        out.push('\u{fffd}');
                        i += 6;
                    }
                    _ => {
                        out.push(char::from_u32(unit).unwrap_or('\u{fffd}'));
                        i += 6;
                    }
                }
            }
            _ => {
                let Some(c) = json.get(i..).and_then(|s| s.chars().next()) else {
                    // Not a character boundary: cannot happen for offsets this
                    // function returns, but never panic.
                    return (out, i, true);
                };
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    (out, i, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn delta(partial: &str) -> String {
        json!({"type": "stream_event", "event": {"type": "content_block_delta",
            "delta": {"type": "input_json_delta", "partial_json": partial}}})
        .to_string()
    }

    #[test]
    fn any_parsed_typed_object_is_an_event_and_nothing_else_is() {
        let thinking = json!({"type": "stream_event", "event": {"type": "content_block_delta",
            "delta": {"type": "thinking_delta", "thinking": "hm"}}})
        .to_string();
        assert!(is_event(&thinking));
        assert!(is_event(&delta("{\"te")));
        assert!(is_event("{\"type\":\"system\"}"));
        for line in [
            "",
            "not json",
            "{\"type\":",
            "{\"type\": 3}",
            "{\"kind\": \"system\"}",
            "[\"type\"]",
            &format!(
                "{{\"type\":\"x\",\"pad\":\"{}\"}}",
                "a".repeat(MAX_LINE_BYTES)
            ),
        ] {
            assert!(!is_event(line), "{line:.30}");
        }
    }

    fn text_delta(text: &str) -> String {
        json!({"type": "stream_event", "event": {"type": "content_block_delta",
            "delta": {"type": "text_delta", "text": text}}})
        .to_string()
    }

    fn feed_all(parts: &[&str]) -> Vec<Option<String>> {
        let mut live = Live::new();
        parts.iter().map(|p| live.feed_line(&delta(p))).collect()
    }

    #[test]
    fn partial_lines_yield_the_text_piece_by_piece() {
        let out = feed_all(&["{\"text\":\"Hel", "lo wor", "ld\",\"calls\":[]}"]);
        assert_eq!(
            out,
            [Some("Hel".into()), Some("lo wor".into()), Some("ld".into())]
        );
    }

    #[test]
    fn nothing_is_emitted_before_the_key_has_arrived() {
        let out = feed_all(&["{\"te", "xt\"", ":", " \"", "Hi"]);
        assert_eq!(out, [None, None, None, None, Some("Hi".into())]);
    }

    #[test]
    fn an_escape_split_across_lines_yields_one_character() {
        let out = feed_all(&["{\"text\":\"caf\\u00", "e9 ok\"}"]);
        assert_eq!(out, [Some("caf".into()), Some("\u{e9} ok".into())]);
        let all: String = out.into_iter().flatten().collect();
        assert_eq!(all.matches('\u{e9}').count(), 1);
    }

    #[test]
    fn a_surrogate_pair_split_across_lines_yields_one_emoji() {
        for cut in [
            ("{\"text\":\"a\\ud83d", "\\ude00b\"}"),
            ("{\"text\":\"a\\ud83d\\", "ude00b\"}"),
            ("{\"text\":\"a\\ud83d\\ud", "e00b\"}"),
            ("{\"text\":\"a\\ud8", "3d\\ude00b\"}"),
        ] {
            let out = feed_all(&[cut.0, cut.1]);
            let all: String = out.into_iter().flatten().collect();
            assert_eq!(all, "a\u{1f600}b", "cut {cut:?}");
        }
    }

    #[test]
    fn simple_escapes_decode() {
        let text = extract_text(r#"{"text":"a\nb\t\"q\" \\ \/ \b\f\r end"}"#).unwrap();
        assert_eq!(text, "a\nb\t\"q\" \\ / \u{8}\u{c}\r end");
    }

    #[test]
    fn lone_surrogates_become_the_replacement_character() {
        assert_eq!(extract_text(r#"{"text":"\udc00x"}"#).unwrap(), "\u{fffd}x");
        assert_eq!(
            extract_text(r#"{"text":"\ud83dx\ud83d\u0041"}"#).unwrap(),
            "\u{fffd}x\u{fffd}A"
        );
    }

    #[test]
    fn an_invalid_escape_ends_the_text() {
        assert_eq!(extract_text(r#"{"text":"ab\qcd"}"#).unwrap(), "ab");
        assert_eq!(extract_text(r#"{"text":"ab\uZZZZcd"}"#).unwrap(), "ab");
    }

    #[test]
    fn a_text_key_inside_another_value_is_never_emitted() {
        let out = feed_all(&[
            "{\"text\":\"hi\",\"calls\":[{\"name\":\"x\",\"arguments\":{\"text\":\"NOPE",
            "\"}}]}",
        ]);
        let all: String = out.into_iter().flatten().collect();
        assert_eq!(all, "hi");
        // Nested only: there is no top-level text at all.
        assert_eq!(extract_text(r#"{"calls":[{"text":"NOPE"}]}"#), None);
        assert_eq!(extract_text(r#"{"a":{"text":"NOPE"}}"#), None);
        // Nested first, top-level later: only the top-level one counts.
        assert_eq!(
            extract_text(r#"{"calls":[{"text":"NOPE","x":"}"}],"text":"yes"}"#).unwrap(),
            "yes"
        );
    }

    #[test]
    fn text_after_a_complete_text_value_is_ignored() {
        let out = feed_all(&["{\"text\":\"a\",", "\"text\":\"b\"}"]);
        let all: String = out.into_iter().flatten().collect();
        assert_eq!(all, "a");
    }

    #[test]
    fn a_non_string_text_value_yields_nothing() {
        assert_eq!(extract_text(r#"{"text":42,"calls":[]}"#), None);
        assert_eq!(extract_text(r#"{"text":null}"#), None);
        assert_eq!(extract_text("[1,2]"), None);
        assert_eq!(extract_text(""), None);
    }

    #[test]
    fn other_lines_yield_nothing() {
        let mut live = Live::new();
        assert_eq!(live.feed_line("not json at all"), None);
        assert_eq!(live.feed_line(""), None);
        assert_eq!(live.feed_line("[1,2,3]"), None);
        assert_eq!(
            live.feed_line(r#"{"type":"result","result":"{\"text\":\"x\"}"}"#),
            None
        );
        assert_eq!(
            live.feed_line(
                r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"hm"}}}"#
            ),
            None
        );
        assert_eq!(
            live.feed_line(r#"{"type":"stream_event","event":{"type":"message_start"}}"#),
            None
        );
        assert_eq!(
            live.feed_line(r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta"}}}"#),
            None
        );
        let big = delta(&"x".repeat(70 * 1024));
        assert!(big.len() > MAX_LINE_BYTES);
        assert_eq!(live.feed_line(&big), None);
        // None of that disturbed a later real line.
        assert_eq!(
            live.feed_line(&delta("{\"text\":\"ok")),
            Some("ok".to_owned())
        );
    }

    #[test]
    fn text_delta_is_used_only_when_no_json_delta_was_seen() {
        let mut live = Live::new();
        assert_eq!(live.feed_line(&text_delta("Hel")), Some("Hel".into()));
        assert_eq!(live.feed_line(&text_delta("lo")), Some("lo".into()));
        assert_eq!(live.feed_line(&text_delta("")), None);
        assert_eq!(live.finish("Hello there"), " there");

        let mut live = Live::new();
        assert_eq!(live.feed_line(&delta("{\"text\":\"A")), Some("A".into()));
        assert_eq!(live.feed_line(&text_delta("IGNORED")), None);
    }

    #[test]
    fn streaming_stops_for_good_after_512_kib_of_deltas() {
        let mut live = Live::new();
        assert_eq!(live.feed_line(&delta("{\"text\":\"")), None);
        let chunk = "a".repeat(8 * 1024);
        let mut emitted = 0usize;
        // Each line stays under the 64 KiB line cap.
        for _ in 0..80 {
            if let Some(piece) = live.feed_line(&delta(&chunk)) {
                emitted += piece.len();
            }
        }
        assert!(emitted <= MAX_STREAM_BYTES, "{emitted}");
        assert!(emitted > 500 * 1024);
        assert_eq!(live.feed_line(&delta("more")), None);
        assert_eq!(live.feed_line(&text_delta("more")), None);
        assert!(live.stopped);
        // The final answer still supplies the rest.
        let final_text = format!("{}tail", "a".repeat(emitted));
        assert_eq!(live.finish(&final_text), "tail");
    }

    #[test]
    fn streaming_gives_up_when_the_text_key_never_shows_up() {
        let mut live = Live::new();
        let filler = format!("{{\"calls\":[\"{}", "z".repeat(8 * 1024));
        assert_eq!(live.feed_line(&delta(&filler)), None);
        assert!(!live.stopped);
        assert_eq!(live.feed_line(&delta(&"z".repeat(10 * 1024))), None);
        assert!(live.stopped);
    }

    #[test]
    fn finish_returns_the_missing_tail_or_nothing() {
        let mut live = Live::new();
        live.feed_line(&delta("{\"text\":\"Hello"));
        assert_eq!(live.finish("Hello, world"), ", world");
        assert_eq!(live.finish("Hello"), "");
        assert_eq!(live.finish("Goodbye"), "", "a mismatch never re-emits");
        assert_eq!(live.finish(""), "");
        // Nothing streamed: the whole answer is the tail.
        assert_eq!(Live::new().finish("whole"), "whole");
    }

    #[test]
    fn every_prefix_of_a_long_line_is_safe() {
        let answer = "Caf\u{e9} \u{1f600} \"quoted\" \\ back\nnew\u{2603}";
        let escaped = serde_json::to_string(answer).unwrap();
        let body = format!(
            "{{\"calls\":[{{\"text\":\"no\"}}],\"text\":{escaped},\"n\":[1,{{}}],\"t\":\"\\ud83d\\ude00\"}}"
        );
        // Raw `\u` escapes too, so the decoder's escape paths are all reached.
        let raw = "{\"text\":\"a\\u00e9\\ud83d\\ude00\\n\\\"b\",\"calls\":[]}".to_owned();
        for source in [body, raw] {
            for end in 0..=source.len() {
                if !source.is_char_boundary(end) {
                    continue;
                }
                let prefix = &source[..end];
                let _ = extract_text(prefix);
                let mut live = Live::new();
                let _ = live.feed_line(&delta(prefix));
                // Garbage lines cut anywhere never panic either.
                let line = delta(&source);
                for cut in 0..=line.len() {
                    if line.is_char_boundary(cut) {
                        let _ = Live::new().feed_line(&line[..cut]);
                    }
                }
            }
        }
        // And the decoded full text is exactly the original.
        let full = format!("{{\"text\":{escaped}}}");
        assert_eq!(extract_text(&full).unwrap(), answer);
        // Streaming it in 3-byte slices reassembles the same text.
        let mut live = Live::new();
        let mut got = String::new();
        let mut at = 0;
        while at < full.len() {
            let mut end = (at + 3).min(full.len());
            while !full.is_char_boundary(end) {
                end += 1;
            }
            if let Some(piece) = live.feed_line(&delta(&full[at..end])) {
                got.push_str(&piece);
            }
            at = end;
        }
        assert_eq!(got, answer);
        assert_eq!(live.finish(answer), "");
    }

    // T-766: Claude Code lines as they really come, with block indexes and
    // block starts, where the model writes the envelope itself as text.

    fn event(event: Value) -> String {
        json!({"type": "stream_event", "event": event}).to_string()
    }

    fn text_start(index: u64) -> String {
        event(json!({"type": "content_block_start", "index": index,
            "content_block": {"type": "text", "text": ""}}))
    }

    fn tool_start(index: u64) -> String {
        event(json!({"type": "content_block_start", "index": index,
            "content_block": {"type": "tool_use", "id": "toolu_1", "name": "StructuredOutput", "input": {}}}))
    }

    fn text_at(index: u64, text: &str) -> String {
        event(json!({"type": "content_block_delta", "index": index,
            "delta": {"type": "text_delta", "text": text}}))
    }

    fn json_at(index: u64, partial: &str) -> String {
        event(json!({"type": "content_block_delta", "index": index,
            "delta": {"type": "input_json_delta", "partial_json": partial}}))
    }

    /// `whole` cut into pieces of about `size` bytes, on character boundaries.
    fn pieces(whole: &str, size: usize) -> Vec<&str> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < whole.len() {
            let mut end = (at + size).min(whole.len());
            while !whole.is_char_boundary(end) {
                end += 1;
            }
            out.push(&whole[at..end]);
            at = end;
        }
        out
    }

    fn shown(live: &mut Live, lines: &[String]) -> String {
        lines
            .iter()
            .filter_map(|line| live.feed_line(line))
            .collect()
    }

    /// The installed batch15 reply: `{"text": "OK", "calls": []}OK`.
    #[test]
    fn an_envelope_written_as_text_then_given_as_the_tool_call_shows_the_answer_once() {
        let envelope = r#"{"text": "OK", "calls": []}"#;
        for size in [1, 4, 9, envelope.len()] {
            let mut lines = vec![text_start(0)];
            lines.extend(pieces(envelope, size).into_iter().map(|p| text_at(0, p)));
            lines.push(tool_start(1));
            lines.extend(pieces(envelope, size).into_iter().map(|p| json_at(1, p)));
            let mut live = Live::new();
            assert_eq!(shown(&mut live, &lines), "OK", "size {size}");
            assert_eq!(live.finish("OK"), "", "size {size}");
        }
        // Without block starts: the new index alone makes a new block.
        let lines = [text_at(0, envelope), json_at(1, envelope)];
        assert_eq!(shown(&mut Live::new(), &lines), "OK");
        // The tool call in a second message, at index 0 again.
        let lines = [
            text_at(0, envelope),
            event(json!({"type": "message_start", "message": {}})),
            json_at(0, envelope),
        ];
        assert_eq!(shown(&mut Live::new(), &lines), "OK");
        // The other order: tool call first, the same envelope as text after.
        let lines = [json_at(0, envelope), text_at(1, envelope)];
        assert_eq!(shown(&mut Live::new(), &lines), "OK");
    }

    /// The installed batch15 long reply that showed as raw JSON only.
    #[test]
    fn a_long_answer_written_only_as_an_envelope_in_text_shows_only_the_answer() {
        let answer = "Here is what the page says.\n\n1. The \"first\" point \u{2013} with a \
                      quote and a backslash \\ here.\n2. Caf\u{e9} \u{1f600} and {braces}.\n\n\
                      That is all.";
        let envelope = format!(
            "{{\"text\": {}, \"calls\": []}}",
            serde_json::to_string(answer).unwrap()
        );
        for size in [1, 3, 7, 64, envelope.len()] {
            let mut lines = vec![text_start(0)];
            lines.extend(pieces(&envelope, size).into_iter().map(|p| text_at(0, p)));
            let mut live = Live::new();
            let got = shown(&mut live, &lines);
            assert_eq!(got, answer, "size {size}");
            assert!(!got.contains("\"calls\""), "size {size}");
            assert_eq!(live.finish(answer), "", "size {size}");
        }
    }

    #[test]
    fn an_envelope_in_a_code_fence_or_after_words_is_read_not_shown() {
        let fenced = "\n```json\n{\"text\": \"Fenced answer\", \"calls\": []}\n```\n";
        for size in [1, 2, 5, fenced.len()] {
            let lines: Vec<String> = pieces(fenced, size)
                .into_iter()
                .map(|p| text_at(0, p))
                .collect();
            assert_eq!(shown(&mut Live::new(), &lines), "Fenced answer");
        }
        let worded = "Sure:\n{ \"text\": \"OK\", \"calls\": [] }";
        for size in [1, 2, 5, worded.len()] {
            let lines: Vec<String> = pieces(worded, size)
                .into_iter()
                .map(|p| text_at(0, p))
                .collect();
            assert_eq!(shown(&mut Live::new(), &lines), "Sure:\nOK", "size {size}");
        }
    }

    #[test]
    fn text_after_an_envelope_in_the_same_block_is_not_shown() {
        let doubled = r#"{"text": "OK", "calls": []}OK"#;
        for size in [1, 3, doubled.len()] {
            let lines: Vec<String> = pieces(doubled, size)
                .into_iter()
                .map(|p| text_at(0, p))
                .collect();
            let mut live = Live::new();
            assert_eq!(shown(&mut live, &lines), "OK");
            assert_eq!(live.finish("OK"), "");
        }
    }

    #[test]
    fn prose_with_braces_still_streams_as_written() {
        let prose = "Use {a} and { \"b\": 1 } or {\"t\": 2}, then a lone {";
        for size in [1, 2, 7, prose.len()] {
            let lines: Vec<String> = pieces(prose, size)
                .into_iter()
                .map(|p| text_at(0, p))
                .collect();
            let mut live = Live::new();
            let got = shown(&mut live, &lines);
            // A trailing brace that could still open an envelope waits for
            // the final answer, which supplies it.
            assert_eq!(got, prose.strip_suffix('{').unwrap(), "size {size}");
            assert_eq!(live.finish(prose), "{");
        }
        // A brace followed by long blank space is not held forever.
        let spaced = format!("a {{{}", " ".repeat(MAX_OPENING_BYTES + 1));
        assert_eq!(shown(&mut Live::new(), &[text_at(0, &spaced)]), spaced);
        // A code fence that is not JSON is prose.
        let code = "```rust\nfn main() {}\n```";
        assert_eq!(shown(&mut Live::new(), &[text_at(0, code)]), code);
    }

    #[test]
    fn a_later_block_that_disagrees_adds_nothing() {
        let lines = [
            json_at(0, r#"{"text":"Hello"#),
            text_at(1, r#"{"text": "Goodbye", "calls": []}"#),
        ];
        let mut live = Live::new();
        assert_eq!(shown(&mut live, &lines), "Hello");
        // A block that starts like the text so far and goes on extends it.
        let lines = [
            json_at(0, r#"{"text":"Hel"#),
            text_at(1, r#"{"text": "Hello there"}"#),
        ];
        assert_eq!(shown(&mut Live::new(), &lines), "Hello there");
        // Prose first, then an answer that differs: the answer is not appended.
        let lines = [text_at(0, "Draft"), json_at(1, r#"{"text":"Final"}"#)];
        let mut live = Live::new();
        assert_eq!(shown(&mut live, &lines), "Draft");
        assert_eq!(live.finish("Final"), "");
        // Prose after structured JSON is never shown.
        let lines = [
            json_at(0, r#"{"text":"A","calls":[]}"#),
            text_at(1, "chatter"),
        ];
        assert_eq!(shown(&mut Live::new(), &lines), "A");
    }

    #[test]
    fn malformed_text_blocks_stay_bounded_and_never_show_an_envelope() {
        // Blank space that never ends gives up instead of growing.
        let mut live = Live::new();
        let blank = " ".repeat(9 * 1024);
        assert_eq!(live.feed_line(&text_at(0, &blank)), None);
        assert_eq!(live.feed_line(&text_at(0, &blank)), None);
        assert!(live.stopped);
        assert_eq!(live.feed_line(&text_at(0, "x")), None);
        assert_eq!(live.finish("whole"), "whole");
        // A fence line that never ends is prose.
        let long_fence = format!("```{}", "j".repeat(MAX_OPENING_BYTES + 1));
        assert_eq!(
            shown(&mut Live::new(), &[text_at(0, &long_fence)]),
            long_fence
        );
        // An envelope cut anywhere, in either line shape, never shows its JSON.
        let envelope = "{\"text\": \"a\\u00e9\\\"b\", \"calls\": [{\"name\": \"x\", \"arguments\": {\"text\": \"NO\"}}]}";
        for end in 0..=envelope.len() {
            let prefix = &envelope[..end];
            for line in [text_at(0, prefix), json_at(0, prefix)] {
                let got = Live::new().feed_line(&line).unwrap_or_default();
                assert!(!got.contains('{') && !got.contains("NO"), "{prefix}: {got}");
                assert!("a\u{e9}\"b".starts_with(&got), "{prefix}: {got}");
            }
        }
    }
}
