//! Live answer text from Claude Code's partial output (T-595).
//!
//! With `--include-partial-messages` Claude Code prints one JSON object per
//! line. The answer is structured output, so its text arrives as
//! `input_json_delta` fragments of `{"text": "...", "calls": [...]}`. This
//! module finds the top-level `"text"` string inside that partial JSON and
//! yields the new part each time. It is purely cosmetic: the final `result`
//! event stays the authority, anything not understood yields nothing, and no
//! input can make it panic or grow without bound. Pure, no I/O.

use serde_json::Value;

/// A line longer than this is ignored.
const MAX_LINE_BYTES: usize = 64 * 1024;
/// Streaming stops for good after this many bytes of deltas.
const MAX_STREAM_BYTES: usize = 512 * 1024;
/// If the `"text"` key is not found in this much JSON, streaming stops.
const MAX_KEY_SEARCH_BYTES: usize = 16 * 1024;

/// Follows one answer as its partial lines arrive.
pub(crate) struct Live {
    /// The partial JSON of the structured answer so far.
    json: String,
    /// Every part of the answer text already handed out.
    text: String,
    /// Bytes of deltas taken in, against [`MAX_STREAM_BYTES`].
    taken: usize,
    /// Byte offset in `json` just after the opening quote of the text value.
    text_start: Option<usize>,
    /// Byte offset in `json` up to which the text is decoded.
    decoded_to: usize,
    /// The text value was closed (or was malformed): nothing more to read.
    text_done: bool,
    /// Streaming was given up (too long, or the key was not found).
    stopped: bool,
    /// An `input_json_delta` was seen, so plain `text_delta`s are ignored.
    seen_json: bool,
}

impl Live {
    pub(crate) fn new() -> Self {
        Self {
            json: String::new(),
            text: String::new(),
            taken: 0,
            text_start: None,
            decoded_to: 0,
            text_done: false,
            stopped: false,
            seen_json: false,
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
        if event.get("type")?.as_str()? != "content_block_delta" {
            return None;
        }
        let delta = event.get("delta")?;
        match delta.get("type")?.as_str()? {
            "input_json_delta" => {
                let partial = delta.get("partial_json")?.as_str()?;
                self.seen_json = true;
                self.take_json(partial)
            }
            "text_delta" => {
                let text = delta.get("text")?.as_str()?;
                if self.seen_json || !self.admit(text.len()) || text.is_empty() {
                    return None;
                }
                self.text.push_str(text);
                Some(text.to_owned())
            }
            _ => None,
        }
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

    fn take_json(&mut self, partial: &str) -> Option<String> {
        if !self.admit(partial.len()) {
            return None;
        }
        self.json.push_str(partial);
        if self.text_start.is_none() {
            let Some(start) = find_text_start(&self.json) else {
                if self.json.len() > MAX_KEY_SEARCH_BYTES {
                    self.stopped = true;
                }
                return None;
            };
            self.text_start = Some(start);
            self.decoded_to = start;
        }
        if self.text_done {
            return None;
        }
        let (fresh, to, done) = decode_string_from(&self.json, self.decoded_to);
        self.decoded_to = to;
        self.text_done = done;
        if fresh.is_empty() {
            return None;
        }
        self.text.push_str(&fresh);
        Some(fresh)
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
}
