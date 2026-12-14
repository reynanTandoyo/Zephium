//! Tool calls a Claude Code model made as its own (T-935).
//!
//! Zephium's tools reach the model as text and come back as the `calls` of the
//! structured answer. Claude Code itself offers a model one tool,
//! `StructuredOutput`, so a model that calls an offered tool (`inspect_style`)
//! the way it would call its own gets "No such tool" back, never runs it, and
//! goes on to apologise or loop until the app's idle limit. The model's intent
//! is clear all the same: this reads those attempts off the output lines, so
//! the call can be run by Zephium and the app can be ended at once. Pure, no
//! I/O. Nothing here is trusted: names must be offered, arguments an object,
//! and the result goes through the same checks as any answer.

use serde_json::{json, Value};

/// A line longer than this is ignored (the reader drops longer ones as well).
const MAX_LINE_BYTES: usize = 64 * 1024;
/// The structured-answer tool, which is how the app delivers a real answer.
const ANSWER_TOOL: &str = "StructuredOutput";

/// Native calls to offered tools seen so far in one run.
pub(crate) struct Native {
    offered: Vec<String>,
    max_calls: usize,
    /// `(name, arguments)` in the order made.
    calls: Vec<(String, Value)>,
    /// What the model said before its first such call.
    text: String,
    /// The `usage` of the message that held the first call.
    usage: Value,
    /// The app has answered such a call (with its error): nothing more is
    /// needed from this run.
    answered: bool,
    /// The model gave a real answer through the structured-output tool.
    gave_answer: bool,
}

impl Native {
    pub(crate) fn new(offered: &[&str], max_calls: usize) -> Self {
        Self {
            offered: offered.iter().map(|name| (*name).to_owned()).collect(),
            max_calls,
            calls: Vec::new(),
            text: String::new(),
            usage: Value::Null,
            answered: false,
            gave_answer: false,
        }
    }

    /// Takes one output line.
    pub(crate) fn feed_line(&mut self, line: &str) {
        if line.len() > MAX_LINE_BYTES || self.answered || !line.contains("\"type\"") {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return;
        };
        match value.get("type").and_then(Value::as_str) {
            Some("assistant") => self.assistant(&value),
            // The app's answer to the call, shown to the model as a tool
            // result, comes after every block of the message that made it.
            Some("user") if !self.calls.is_empty() => self.answered = true,
            _ => {}
        }
    }

    fn assistant(&mut self, value: &Value) {
        let Some(message) = value.get("message") else {
            return;
        };
        let Some(blocks) = message.get("content").and_then(Value::as_array) else {
            return;
        };
        for block in blocks {
            match block.get("type").and_then(Value::as_str) {
                Some("text") if self.calls.is_empty() => {
                    if let Some(text) = block.get("text").and_then(Value::as_str) {
                        if !self.text.is_empty() && !text.is_empty() {
                            self.text.push_str("\n\n");
                        }
                        self.text.push_str(text);
                    }
                }
                Some("tool_use") => {
                    let Some(name) = block.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    if name == ANSWER_TOOL {
                        self.gave_answer = true;
                        continue;
                    }
                    let arguments = block.get("input").filter(|input| input.is_object());
                    if let (true, true, Some(arguments)) = (
                        self.offered.iter().any(|offered| offered == name),
                        self.calls.len() < self.max_calls,
                        arguments,
                    ) {
                        if self.calls.is_empty() {
                            self.usage = message.get("usage").cloned().unwrap_or(Value::Null);
                        }
                        self.calls.push((name.to_owned(), arguments.clone()));
                    }
                }
                _ => {}
            }
        }
    }

    /// The run is only waiting on a model that has been told "No such tool":
    /// end it.
    pub(crate) fn should_stop(&self) -> bool {
        self.answered && !self.calls.is_empty() && !self.gave_answer
    }

    /// How many native calls to offered tools were seen.
    pub(crate) fn attempts(&self) -> usize {
        self.calls.len()
    }

    /// The `usage` the app reported with the first call.
    pub(crate) fn usage(&self) -> &Value {
        &self.usage
    }

    /// The answer these calls make, in the shape of the structured answer,
    /// when there are any.
    pub(crate) fn answer(&self) -> Option<Value> {
        if self.calls.is_empty() {
            return None;
        }
        let calls: Vec<Value> = self
            .calls
            .iter()
            .map(|(name, arguments)| json!({"name": name, "arguments": arguments}))
            .collect();
        Some(json!({"text": self.text.trim(), "calls": calls}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool_use(name: &str, input: &str) -> String {
        format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"t1","name":"{name}","input":{input}}}],"usage":{{"input_tokens":2,"cache_read_input_tokens":9,"output_tokens":4}}}}}}"#
        )
    }

    const ERROR_RESULT: &str = r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"<tool_use_error>Error: No such tool available: inspect_style</tool_use_error>","is_error":true,"tool_use_id":"t1"}]}}"#;

    #[test]
    fn a_native_call_to_an_offered_tool_becomes_a_call_and_ends_the_run() {
        let mut native = Native::new(&["inspect_style", "restyle"], 1);
        native.feed_line(r#"{"type":"system","subtype":"init"}"#);
        native.feed_line(
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"I'll look first."}]}}"#,
        );
        native.feed_line(&tool_use("inspect_style", r#"{"page":"a"}"#));
        assert!(!native.should_stop(), "wait for the app's answer");
        native.feed_line(ERROR_RESULT);
        assert!(native.should_stop());
        assert_eq!(native.attempts(), 1);
        assert_eq!(native.usage()["cache_read_input_tokens"], 9);
        assert_eq!(
            native.answer().unwrap(),
            json!({"text": "I'll look first.", "calls": [{"name": "inspect_style", "arguments": {"page": "a"}}]})
        );
    }

    #[test]
    fn only_offered_tools_with_object_arguments_count() {
        let mut native = Native::new(&["inspect_style"], 4);
        native.feed_line(&tool_use("Bash", r#"{"command":"dir"}"#));
        native.feed_line(&tool_use("inspect_style", r#""not an object""#));
        native.feed_line(&tool_use("inspect_style", "[1]"));
        native.feed_line(ERROR_RESULT);
        assert_eq!(native.attempts(), 0);
        assert!(!native.should_stop());
        assert!(native.answer().is_none());
    }

    #[test]
    fn a_real_answer_is_never_cut_off() {
        let mut native = Native::new(&["inspect_style"], 1);
        native.feed_line(&tool_use("StructuredOutput", r#"{"text":"hi","calls":[]}"#));
        native.feed_line(
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"Structured output provided successfully"}]}}"#,
        );
        assert!(!native.should_stop());
        assert!(native.answer().is_none());
        // A native attempt followed by the real answer in the same message
        // does not cut the run short.
        let mut native = Native::new(&["inspect_style"], 1);
        native.feed_line(&tool_use("inspect_style", r#"{"page":"a"}"#));
        native.feed_line(&tool_use("StructuredOutput", r#"{"text":"hi","calls":[]}"#));
        native.feed_line(ERROR_RESULT);
        assert!(!native.should_stop());
    }

    #[test]
    fn calls_are_capped_and_text_after_the_first_is_left_out() {
        let mut native = Native::new(&["a", "b"], 1);
        native.feed_line(&tool_use("a", "{}"));
        native.feed_line(&tool_use("b", "{}"));
        native.feed_line(
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"I can't."}]}}"#,
        );
        assert_eq!(native.attempts(), 1);
        assert_eq!(
            native.answer().unwrap(),
            json!({"text": "", "calls": [{"name": "a", "arguments": {}}]})
        );
        let mut many = Native::new(&["a", "b"], 8);
        many.feed_line(&tool_use("a", "{}"));
        many.feed_line(&tool_use("b", r#"{"x":1}"#));
        assert_eq!(many.attempts(), 2);
    }

    #[test]
    fn unreadable_and_oversized_lines_yield_nothing() {
        let mut native = Native::new(&["a"], 1);
        for line in [
            "",
            "not json",
            "{",
            r#"{"type":"assistant"}"#,
            r#"{"type":1}"#,
        ] {
            native.feed_line(line);
        }
        native.feed_line(&"x".repeat(MAX_LINE_BYTES + 1));
        assert_eq!(native.attempts(), 0);
    }
}
