//! Page translation (fork T-959): the closed scripts that collect a page's
//! visible text nodes, write translations back by handle, switch between the
//! original and the translation, and restore. Every script is fixed text with
//! numbers and JSON that Rust serialised itself; every answer is hostile page
//! data, decoded under fixed ceilings. Text is only ever written through
//! `Text.data`, never as markup.

use serde_json::Value;

/// Most text nodes one pass collects.
pub const MAX_SEGMENTS: usize = 1_500;
/// Most UTF-8 bytes of text one pass collects.
pub const MAX_TOTAL_BYTES: usize = 200 * 1_024;
/// Longest single text node taken, in UTF-16 units; longer ones are skipped.
pub const MAX_SEGMENT_UNITS: usize = 2_000;
/// Most translated segments one apply call carries.
pub const MAX_APPLY_SEGMENTS: usize = 200;
/// Most UTF-8 bytes of translated text one apply call carries.
pub const MAX_APPLY_BYTES: usize = 160 * 1_024;
/// Longest answer from the page accepted, in bytes. The collect answer is
/// JSON inside a JSON string, so escapes can double its size.
pub const MAX_WIRE_BYTES: usize = 2 * 1_024 * 1_024;

/// One closed operation on a tab's translation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PageTranslateOp {
    /// Restores any earlier translation, then collects the visible text.
    Collect,
    /// Writes `texts` into the collected nodes starting at `offset`.
    Apply { offset: usize, texts: Vec<String> },
    /// Shows the translation (`true`) or the original (`false`).
    Show { translated: bool },
    /// Restores the original text and forgets the collection.
    Close,
}

/// Why an operation did not run or finish.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageTranslateFailure {
    /// The tab navigated or closed.
    PageChanged,
    /// The page could not be scripted or its answer was refused.
    Unavailable,
}

/// The committed navigation's id and the script's raw answer.
pub type PageTranslateAnswer = (u64, String);

/// Called once with the answer or why there is none.
pub type PageTranslateDone =
    Box<dyn FnOnce(Result<PageTranslateAnswer, PageTranslateFailure>) + Send>;

/// What a collect found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Collected {
    /// The page's declared language, a lowercase primary subtag, or empty.
    pub lang: String,
    /// The text of each node, trimmed, in reading order. A text's position is
    /// its handle.
    pub texts: Vec<String>,
    /// More text was on the page than one pass takes.
    pub more: bool,
}

const COLLECT_JS: &str = include_str!("page_translate_js/collect.js");

const APPLY_JS: &str = include_str!("page_translate_js/apply.js");

const SHOW_JS: &str = include_str!("page_translate_js/show.js");

const CLOSE_JS: &str = include_str!("page_translate_js/close.js");

/// Whether `texts` stay inside the ceilings of one apply call.
fn apply_within_ceilings(texts: &[String]) -> bool {
    texts.len() <= MAX_APPLY_SEGMENTS
        && texts.iter().map(String::len).sum::<usize>() <= MAX_APPLY_BYTES
}

/// The script for `op`, or `None` when the operation is out of bounds.
pub fn script(op: &PageTranslateOp) -> Option<String> {
    match op {
        PageTranslateOp::Collect => Some(
            COLLECT_JS
                .replace("__MAX_SEG__", &MAX_SEGMENTS.to_string())
                .replace("__MAX_BYTES__", &MAX_TOTAL_BYTES.to_string())
                .replace("__MAX_UNITS__", &MAX_SEGMENT_UNITS.to_string()),
        ),
        PageTranslateOp::Apply { offset, texts } => {
            if texts.is_empty() || *offset >= MAX_SEGMENTS || !apply_within_ceilings(texts) {
                return None;
            }
            let json = serde_json::to_string(texts).ok()?;
            // U+2028/9 are valid in a JSON string since ES2019, but keeping
            // them escaped keeps the literal safe in any engine.
            let json = json
                .replace('\u{2028}', "\\u2028")
                .replace('\u{2029}', "\\u2029");
            Some(
                APPLY_JS
                    .replace("__OFFSET__", &offset.to_string())
                    .replace("__TEXTS__", &json),
            )
        }
        PageTranslateOp::Show { translated } => {
            Some(SHOW_JS.replace("__TRANSLATED__", if *translated { "true" } else { "false" }))
        }
        PageTranslateOp::Close => Some(CLOSE_JS.to_owned()),
    }
}

/// Decodes the evaluate result, a JSON string holding the script's own JSON
/// text, under the wire ceiling.
fn unwrap_wire(result: &str) -> Option<String> {
    if result.len() > MAX_WIRE_BYTES {
        return None;
    }
    serde_json::from_str::<String>(result).ok()
}

/// A page language as a lowercase primary subtag; anything else is empty.
fn primary_language(declared: &str) -> String {
    let primary = declared.split(['-', '_']).next().unwrap_or_default();
    if (2..=3).contains(&primary.len()) && primary.bytes().all(|b| b.is_ascii_alphabetic()) {
        primary.to_ascii_lowercase()
    } else {
        String::new()
    }
}

/// Decodes a collect answer, or `None` when anything is off: a count that
/// disagrees with the texts, too many or too large texts, empty texts, or a
/// text that is not a string.
pub fn parse_collect(result: &str) -> Option<Collected> {
    let wire: Value = serde_json::from_str(&unwrap_wire(result)?).ok()?;
    let object = wire.as_object()?;
    if object.get("v")?.as_u64()? != 1 {
        return None;
    }
    let items = object.get("texts")?.as_array()?;
    if object.get("n")?.as_u64()? != items.len() as u64 || items.len() > MAX_SEGMENTS {
        return None;
    }
    let mut texts = Vec::with_capacity(items.len());
    let mut total = 0usize;
    for item in items {
        let text = item.as_str()?;
        if text.trim().is_empty() || text.encode_utf16().count() > MAX_SEGMENT_UNITS {
            return None;
        }
        total = total.checked_add(text.len())?;
        texts.push(text.to_owned());
    }
    if total > MAX_TOTAL_BYTES {
        return None;
    }
    Some(Collected {
        lang: primary_language(
            object
                .get("lang")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        ),
        texts,
        more: object.get("more").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// Decodes an apply, show or close answer: how many nodes changed. `None`
/// when the page's state is gone (`-1`) or the answer is not one.
pub fn parse_applied(result: &str) -> Option<u32> {
    let wire: Value = serde_json::from_str(&unwrap_wire(result)?).ok()?;
    let applied = wire.as_object()?.get("applied")?.as_i64()?;
    u32::try_from(applied)
        .ok()
        .filter(|n| *n as usize <= MAX_SEGMENTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap(inner: &str) -> String {
        serde_json::to_string(inner).unwrap()
    }

    #[test]
    fn collect_script_carries_the_ceilings_and_skips_code() {
        let script = script(&PageTranslateOp::Collect).unwrap();
        assert!(script.contains("MAX_SEG = 1500"));
        assert!(script.contains("MAX_BYTES = 204800"));
        assert!(!script.contains("__MAX"));
        for skipped in [
            "\"CODE\"",
            "\"PRE\"",
            "\"SCRIPT\"",
            "\"INPUT\"",
            "\"TEXTAREA\"",
        ] {
            assert!(script.contains(skipped), "{skipped}");
        }
    }

    #[test]
    fn apply_script_embeds_texts_as_json_data_only() {
        let hostile = "\"});alert(1);//\u{2028}</script>".to_owned();
        let script = script(&PageTranslateOp::Apply {
            offset: 7,
            texts: vec![hostile],
        })
        .unwrap();
        assert!(script.contains("offset = 7"));
        assert!(!script.contains('\u{2028}'));
        assert!(script.contains("\\\"});alert(1);//"));
        assert!(!script.contains("__OFFSET__") && !script.contains("__TEXTS__"));
    }

    #[test]
    fn apply_refuses_empty_oversized_and_far_offsets() {
        let ok = |offset, texts: Vec<String>| {
            script(&PageTranslateOp::Apply { offset, texts }).is_some()
        };
        assert!(ok(0, vec!["a".into()]));
        assert!(!ok(0, Vec::new()));
        assert!(!ok(MAX_SEGMENTS, vec!["a".into()]));
        assert!(!ok(0, vec!["a".into(); MAX_APPLY_SEGMENTS + 1]));
        assert!(!ok(0, vec!["a".repeat(MAX_APPLY_BYTES + 1)]));
    }

    #[test]
    fn show_and_close_scripts_are_fixed() {
        assert!(script(&PageTranslateOp::Show { translated: true })
            .unwrap()
            .contains("translated = true"));
        assert!(script(&PageTranslateOp::Show { translated: false })
            .unwrap()
            .contains("translated = false"));
        assert!(script(&PageTranslateOp::Close)
            .unwrap()
            .contains("delete window[KEY]"));
    }

    #[test]
    fn parses_a_collect_answer() {
        let answer = wrap(r#"{"v":1,"lang":"DE-at","n":2,"texts":["Hallo","Welt"],"more":true}"#);
        let collected = parse_collect(&answer).unwrap();
        assert_eq!(collected.lang, "de");
        assert_eq!(collected.texts, ["Hallo", "Welt"]);
        assert!(collected.more);
    }

    #[test]
    fn refuses_a_hostile_collect_answer() {
        let refused = |inner: &str| parse_collect(&wrap(inner)).is_none();
        // Not the program's version, or the program failed.
        assert!(refused(r#"{"v":0}"#));
        assert!(refused(r#"{"v":2,"n":0,"texts":[]}"#));
        // The count disagrees with the texts.
        assert!(refused(r#"{"v":1,"n":3,"texts":["a","b"]}"#));
        // A text that is not a string.
        assert!(refused(r#"{"v":1,"n":1,"texts":[7]}"#));
        assert!(refused(r#"{"v":1,"n":1,"texts":[null]}"#));
        // Empty text.
        assert!(refused(r#"{"v":1,"n":1,"texts":["  "]}"#));
        // One text over the node ceiling.
        let long = "a".repeat(MAX_SEGMENT_UNITS + 1);
        assert!(refused(&format!(r#"{{"v":1,"n":1,"texts":["{long}"]}}"#)));
        // Not JSON at all, and a result that is not a string.
        assert!(parse_collect(&wrap("not json")).is_none());
        assert!(parse_collect("42").is_none());
        assert!(parse_collect("null").is_none());
    }

    #[test]
    fn refuses_too_many_segments_and_too_many_bytes() {
        let many = vec!["x"; MAX_SEGMENTS + 1];
        let inner = serde_json::json!({"v":1,"n":many.len(),"texts":many}).to_string();
        assert!(parse_collect(&wrap(&inner)).is_none());

        // 150 texts of 1999 bytes pass the per-text ceiling but not the total.
        let body = "a".repeat(MAX_SEGMENT_UNITS - 1);
        let texts = vec![body; 150];
        let inner = serde_json::json!({"v":1,"n":texts.len(),"texts":texts}).to_string();
        assert!(parse_collect(&wrap(&inner)).is_none());
    }

    #[test]
    fn refuses_an_answer_over_the_wire_ceiling() {
        let huge = "a".repeat(MAX_WIRE_BYTES + 1);
        assert!(parse_collect(&wrap(&huge)).is_none());
        assert!(parse_applied(&wrap(&huge)).is_none());
    }

    #[test]
    fn language_is_a_lowercase_primary_subtag_or_empty() {
        assert_eq!(primary_language("zh-Hant-TW"), "zh");
        assert_eq!(primary_language("EN"), "en");
        assert_eq!(primary_language("x"), "");
        assert_eq!(primary_language("<script>"), "");
        assert_eq!(primary_language(""), "");
    }

    #[test]
    fn parses_applied_counts_and_refuses_gone_state() {
        assert_eq!(parse_applied(&wrap(r#"{"applied":12}"#)), Some(12));
        assert_eq!(parse_applied(&wrap(r#"{"applied":0}"#)), Some(0));
        // The page's state is gone: a new document.
        assert_eq!(parse_applied(&wrap(r#"{"applied":-1}"#)), None);
        assert_eq!(parse_applied(&wrap(r#"{"applied":99999}"#)), None);
        assert_eq!(parse_applied(&wrap(r#"{"applied":"3"}"#)), None);
        assert_eq!(parse_applied(&wrap("{}")), None);
    }
}
