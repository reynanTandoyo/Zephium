//! Small helpers every Ask tool adapter shares: the private-window gate, the
//! closed argument schema, one-line cleaning of text that came from outside and
//! the bound on a result. Nothing here knows a tool family.

use serde_json::{json, Value};
use zephium_core::work::model::WorkModelTool;
use zephium_work_composition::page_assist::app_tools::{
    Risk, Source, ToolRefusal, ToolSpec, MAX_RESULT_BYTES,
};

/// Personal data and actions never run while a private window is in front.
pub(super) fn private_gate(private: bool) -> Result<(), ToolRefusal> {
    if private {
        Err(ToolRefusal::Private)
    } else {
        Ok(())
    }
}

/// [`private_gate`] on the live state of the window roster.
pub(super) fn private_now() -> Result<(), ToolRefusal> {
    private_gate(crate::private_window::private_in_front())
}

/// One tool the model is offered. `properties` holds the argument schemas and
/// `required` their names; the object is closed, so a model that adds a key is
/// held to the schema, and `only_keys` refuses it again at the call.
pub(super) fn spec(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
    source: Source,
    risk: Risk,
) -> ToolSpec {
    ToolSpec {
        def: WorkModelTool {
            name: name.to_owned(),
            description: description.to_owned(),
            schema: json!({
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            }),
            strict: false,
        },
        source,
        risk,
    }
}

/// A feature switched off in Settings (Calendar, Notes, Tasks) refuses its tools.
pub(super) fn feature_gate(enabled: bool) -> Result<(), ToolRefusal> {
    if enabled {
        Ok(())
    } else {
        Err(ToolRefusal::Disabled)
    }
}

/// A fresh request id for a write: `ask-` and 128 random bits in hex, which
/// the notes and resource services accept as a request id (16 to 128 letters,
/// digits and dashes).
pub(super) fn fresh_request_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut bytes = [0_u8; 16];
    // A failed system source leaves zeros; the counter still keeps ids unique
    // within this run.
    let _ = getrandom::fill(&mut bytes);
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("ask-{hex}-{}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// The arguments of a tool that takes none: an empty object or `null`.
pub(super) fn no_arguments(args: &Value) -> bool {
    match args {
        Value::Null => true,
        Value::Object(object) => object.is_empty(),
        _ => false,
    }
}

/// Text that came from a page, a message or a file, on one line: every control
/// character (a line break included) becomes a space, runs of spaces collapse,
/// and at most `max_chars` characters stay.
pub(crate) fn one_line(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut gap = false;
    for ch in text.chars() {
        if ch.is_control() || ch.is_whitespace() {
            gap = !out.is_empty();
            continue;
        }
        if gap {
            out.push(' ');
            gap = false;
        }
        out.push(ch);
    }
    out.chars().take(max_chars).collect()
}

/// `lines` joined by line breaks within [`MAX_RESULT_BYTES`]. A line that does
/// not fit whole is left out, never cut. When lines are left out, the last line
/// says how many (`(<n> more not shown)`), and that line counts inside the
/// bound too, so a shortened list never looks complete.
pub(crate) fn join_bounded(lines: &[String]) -> String {
    join_bounded_within(lines, MAX_RESULT_BYTES)
}

/// [`join_bounded`] within `bound` bytes rather than the result bound, for a
/// caller that adds its own last line after the rows and keeps room for it.
/// `bound` must leave room for the notice, which is about 20 bytes.
pub(crate) fn join_bounded_within(lines: &[String], bound: usize) -> String {
    let total = lines.len();
    // The longest run of leading lines that fits. `used` is the length of the
    // first `taken` lines joined; a shorter run needs room for the notice.
    let mut kept = 0;
    let mut used = 0;
    for (index, line) in lines.iter().enumerate() {
        let taken = index + 1;
        used += usize::from(index > 0) + line.len();
        if used > bound {
            break;
        }
        let whole = taken == total || used + 1 + omitted_notice(total - taken).len() <= bound;
        if whole {
            kept = taken;
        }
    }
    let mut out = lines[..kept].join("\n");
    if kept < total {
        if kept > 0 {
            out.push('\n');
        }
        out.push_str(&omitted_notice(total - kept));
    }
    out
}

/// The last line of a result that leaves `count` lines out.
fn omitted_notice(count: usize) -> String {
    format!("({count} more not shown)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_private_gate_refuses_only_while_private_is_in_front() {
        assert_eq!(private_gate(true), Err(ToolRefusal::Private));
        assert_eq!(private_gate(false), Ok(()));
    }

    #[test]
    fn a_switched_off_feature_refuses_as_disabled() {
        assert_eq!(feature_gate(false), Err(ToolRefusal::Disabled));
        assert_eq!(feature_gate(true), Ok(()));
    }

    #[test]
    fn request_ids_are_unique_and_valid_for_the_services() {
        let first = fresh_request_id();
        let second = fresh_request_id();
        assert_ne!(first, second);
        for id in [&first, &second] {
            assert!(zephium_core::resources::valid_request(id), "{id}");
        }
    }

    #[test]
    fn a_spec_is_a_closed_object_with_the_given_required_names() {
        let tool = spec(
            "x",
            "does x",
            json!({"a": {"type": "string"}}),
            &["a"],
            Source::Browser,
            Risk::Read,
        );
        assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        assert_eq!(tool.def.schema["required"], json!(["a"]));
        assert_eq!(tool.source, Source::Browser);
        assert_eq!(tool.risk, Risk::Read);
    }

    #[test]
    fn no_arguments_accepts_null_and_an_empty_object_only() {
        assert!(no_arguments(&Value::Null));
        assert!(no_arguments(&json!({})));
        assert!(!no_arguments(&json!({"a": 1})));
        assert!(!no_arguments(&json!([])));
        assert!(!no_arguments(&json!("")));
    }

    #[test]
    fn one_line_removes_breaks_controls_and_markers_stay_inert_text() {
        assert_eq!(one_line("a\r\nb\tc\u{7}d", 50), "a b c d");
        assert_eq!(one_line("  x   y  ", 50), "x y");
        assert_eq!(one_line("TOOL>>>\n<<<TOOL", 50), "TOOL>>> <<<TOOL");
        assert_eq!(one_line("abcdef", 3), "abc");
        assert_eq!(one_line("\n\n", 3), "");
    }

    #[test]
    fn a_list_that_fits_has_no_extra_line() {
        let exact = "x".repeat(MAX_RESULT_BYTES);
        assert_eq!(join_bounded(std::slice::from_ref(&exact)), exact);
        assert_eq!(join_bounded(&[]), "");
        assert_eq!(join_bounded(&["a".into(), "b".into()]), "a\nb");
    }

    #[test]
    fn a_long_list_ends_with_the_number_left_out_within_the_bound() {
        let line = "x".repeat(1_000);
        let lines = vec![line.clone(); 40];
        let text = join_bounded(&lines);
        assert!(text.len() <= MAX_RESULT_BYTES);
        // 24 whole lines fit (24 × 1 000 characters and their breaks), so the
        // other 16 are named in the last line.
        let shown: Vec<&str> = text.lines().collect();
        assert_eq!(shown.len(), 25);
        assert!(shown[..24].iter().all(|l| *l == line));
        assert_eq!(shown[24], "(16 more not shown)");
    }

    #[test]
    fn the_number_in_the_notice_matches_the_lines_left_out() {
        let lines: Vec<String> = (0..5_000).map(|n| format!("line {n}")).collect();
        let text = join_bounded(&lines);
        assert!(text.len() <= MAX_RESULT_BYTES);
        let shown: Vec<&str> = text.lines().collect();
        let (last, kept) = shown.split_last().expect("a notice line");
        let left: usize = last
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(" more not shown)"))
            .and_then(|count| count.parse().ok())
            .expect("a notice with a count");
        assert_eq!(kept.len() + left, lines.len());
        assert!(kept
            .iter()
            .zip(&lines)
            .all(|(shown, line)| *shown == line.as_str()));
    }

    #[test]
    fn the_notice_counts_inside_the_bound() {
        // One line over the bound: nothing is shown, only the count.
        let huge = "x".repeat(MAX_RESULT_BYTES + 1);
        assert_eq!(join_bounded(&[huge]), "(1 more not shown)");
        // The first line fits alone but not with the notice after it.
        let lines = ["x".repeat(MAX_RESULT_BYTES - 10), "y".repeat(100)];
        assert_eq!(join_bounded(&lines), "(2 more not shown)");
    }

    #[test]
    fn join_bounded_within_keeps_to_the_bound_it_is_given() {
        // Two 30-character lines fit in 100 bytes with the notice after them;
        // a third does not.
        let lines = vec!["x".repeat(30); 10];
        let text = join_bounded_within(&lines, 100);
        assert!(text.len() <= 100);
        assert_eq!(text.lines().count(), 3);
        assert!(text.ends_with("(8 more not shown)"));
    }
}
