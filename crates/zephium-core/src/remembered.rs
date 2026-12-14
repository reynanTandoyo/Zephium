//! Fork (T-936): small UI choices the frame remembers across restarts, stored
//! in the `ui.remembered` setting.
//!
//! The privileged frame gets a fresh WebView2 profile on every run, so the
//! frame's own storage cannot hold a choice such as a folded rail. The frame
//! keeps those choices in this one bounded setting instead.

use serde_json::Value;

/// Most entries the setting may hold.
pub const MAX_REMEMBERED_ENTRIES: usize = 64;
/// Longest entry key, in bytes.
pub const MAX_REMEMBERED_KEY_BYTES: usize = 64;
/// Longest entry value, in characters.
pub const MAX_REMEMBERED_VALUE_CHARS: usize = 4096;
/// Longest whole setting value, in bytes.
pub const MAX_REMEMBERED_BYTES: usize = 16 * 1024;

fn key_allowed(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_REMEMBERED_KEY_BYTES
        && key
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b':' | b'-'))
}

/// Whether a stored `ui.remembered` value is acceptable.
///
/// The value is empty, or a JSON object of at most 64 entries. Each key is 1 to
/// 64 characters of `[a-z0-9._:-]` and each value is a string of at most 4096
/// characters without control characters. The whole text is at most 16 KiB.
/// Anything else, including malformed JSON, a non-object, or a non-string
/// value, is refused.
pub fn remembered_allowed(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    if value.len() > MAX_REMEMBERED_BYTES {
        return false;
    }
    let Ok(Value::Object(entries)) = serde_json::from_str::<Value>(value) else {
        return false;
    };
    entries.len() <= MAX_REMEMBERED_ENTRIES
        && entries.iter().all(|(key, entry)| {
            key_allowed(key)
                && entry.as_str().is_some_and(|text| {
                    text.chars().count() <= MAX_REMEMBERED_VALUE_CHARS
                        && !text.chars().any(char::is_control)
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(count: usize) -> String {
        let body = (0..count)
            .map(|index| format!("\"k{index}\":\"v\""))
            .collect::<Vec<_>>()
            .join(",");
        format!("{{{body}}}")
    }

    #[test]
    fn empty_and_small_objects_are_accepted() {
        for value in [
            "",
            "{}",
            r#"{"zephium.rail.tabs-fold.v1":"folded"}"#,
            r#"{"a":"","b:c_d.e-f":"x"}"#,
            r#"{"zephium.mail.folders.v1":"{\"collapsed\":[\"id\"],\"labelsOpen\":[]}"}"#,
        ] {
            assert!(remembered_allowed(value), "{value:?}");
        }
    }

    #[test]
    fn the_entry_count_is_bounded() {
        assert!(remembered_allowed(&entries(64)));
        assert!(!remembered_allowed(&entries(65)));
    }

    #[test]
    fn key_shape_is_enforced() {
        let long = format!("{{\"{}\":\"x\"}}", "a".repeat(65));
        let longest = format!("{{\"{}\":\"x\"}}", "a".repeat(64));
        assert!(!remembered_allowed(&long));
        assert!(remembered_allowed(&longest));
        for value in [
            r#"{"":"x"}"#,
            r#"{"Upper":"x"}"#,
            r#"{"has space":"x"}"#,
            r#"{"slash/key":"x"}"#,
            r#"{"é":"x"}"#,
        ] {
            assert!(!remembered_allowed(value), "{value:?}");
        }
    }

    #[test]
    fn value_shape_is_enforced() {
        let at_limit = format!("{{\"a\":\"{}\"}}", "x".repeat(4096));
        let over = format!("{{\"a\":\"{}\"}}", "x".repeat(4097));
        assert!(remembered_allowed(&at_limit));
        assert!(!remembered_allowed(&over));
        for value in [
            r#"{"a":1}"#,
            r#"{"a":true}"#,
            r#"{"a":null}"#,
            r#"{"a":["x"]}"#,
            r#"{"a":{"b":"c"}}"#,
            r#"{"a":"line\nbreak"}"#,
            r#"{"a":"tab\t"}"#,
            r#"{"a":"nul\u0000"}"#,
        ] {
            assert!(!remembered_allowed(value), "{value:?}");
        }
    }

    #[test]
    fn malformed_json_and_other_shapes_are_refused() {
        for value in [
            "{",
            "}",
            r#"{"a":"x""#,
            r#"{"a":"x",}"#,
            r#"{'a':'x'}"#,
            "null",
            "[]",
            r#"["a"]"#,
            r#""text""#,
            "42",
            "folded",
            r#"{"a":"x"} trailing"#,
            " ",
        ] {
            assert!(!remembered_allowed(value), "{value:?}");
        }
    }

    #[test]
    fn the_whole_value_is_bounded() {
        // 5 entries of 4096 characters stay under 64 entries but pass 16 KiB.
        let value = (0..5)
            .map(|index| format!("\"k{index}\":\"{}\"", "x".repeat(4096)))
            .collect::<Vec<_>>()
            .join(",");
        assert!(!remembered_allowed(&format!("{{{value}}}")));
        let padded = format!("{{\"a\":\"x\"{}}}", " ".repeat(MAX_REMEMBERED_BYTES));
        assert!(!remembered_allowed(&padded));
    }

    #[test]
    fn the_setting_is_stored_through_the_preference_validator() {
        use crate::preferences::{value_allowed, KEYS};
        assert!(KEYS.contains(&"ui.remembered"));
        assert!(value_allowed("ui.remembered", ""));
        assert!(value_allowed("ui.remembered", r#"{"a.b":"folded"}"#));
        assert!(!value_allowed("ui.remembered", "{"));
        assert!(!value_allowed("ui.remembered", r#"{"A":"x"}"#));
    }
}
