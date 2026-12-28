//! The interface through which the desktop offers Zephium-app tools (Mail,
//! Calendar, Notes, Tasks, Bookmarks, History, Downloads, PDF, Settings, the
//! sandbox and cross-Space tabs) to the assistant. The service knows only a
//! tool's name, source, risk class and bounded result, never how Mail or
//! Calendar work; each tool lives in its own adapter file in the desktop.
//!
//! Permission decisions are taken by the service, in Rust, before `run` is
//! called (see `docs/fork-ask-zephium.md`, D6). An adapter never decides on its
//! own that an action is allowed.

use std::borrow::Cow;

use serde_json::Value;
use zephium_core::ids::ProfileId;
use zephium_core::work::model::WorkModelTool;

use super::app_groups::Row;
use super::port::BoxFuture;

/// Largest tool result, in bytes.
pub const MAX_RESULT_BYTES: usize = 24 * 1024;
/// Most rows a preview shows.
pub const MAX_PREVIEW_ROWS: usize = 12;
/// Longest preview label, in characters.
pub const MAX_PREVIEW_LABEL_CHARS: usize = 160;

/// Which part of the app a tool works on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Source {
    Browser,
    Pdf,
    Mail,
    Calendar,
    Notes,
    Tasks,
    Bookmarks,
    History,
    Downloads,
    Settings,
    Sandbox,
}

/// How far a tool's effect reaches; the permission rules read it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Risk {
    /// Reads state that is not personal.
    Read,
    /// Reads personal data.
    ReadPrivate,
    /// Changes something that can be undone.
    Change,
    /// Changes something that cannot be undone.
    Destructive,
    /// Leaves this computer.
    Outward,
}

impl Risk {
    /// Whether a call of this risk only looks: it changes nothing.
    #[must_use]
    pub fn is_look(self) -> bool {
        matches!(self, Risk::Read | Risk::ReadPrivate)
    }
}

/// One tool: what the model is told, where it works and how risky it is.
#[derive(Clone)]
pub struct ToolSpec {
    /// Name, description and closed argument schema the model sees.
    pub def: WorkModelTool,
    pub source: Source,
    pub risk: Risk,
}

/// One call of a tool, as the service admits it.
#[derive(Clone, Debug)]
pub struct ToolRequest {
    pub profile: ProfileId,
    pub space: String,
    pub conversation: String,
    pub name: String,
    pub args: Value,
    /// How many things a run has changed so far; a tool that works in parts
    /// counts here, and the card of a stopped run reads it.
    pub done: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// What the finished parts of a mail call changed, for its Undo.
    pub changed: super::undo::MailChanges,
}

/// What the person sees before an action runs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ToolPreview {
    /// At most 160 characters and never the content of a message.
    pub label: String,
    /// At most 12 label and value rows.
    pub rows: Vec<(String, String)>,
    /// The text of an email to send, or a script, when the card shows one.
    pub body: Option<String>,
    /// How many things the call changes: the messages of a mail call, and 1 for
    /// any other change. A look is 0. The amount limit reads it.
    pub items: u32,
}

/// A tool's result: at most 24 KiB of text, framed as untrusted data by the
/// service before it reaches the model.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ToolOutput {
    pub content: String,
    /// How to put back what the call changed, when that is possible.
    pub undo: Option<super::undo::UndoAction>,
}

/// Why a tool did not run. The model gets only the closed sentence of
/// [`ToolRefusal::message`], never text from outside.
/// The only variable part is an argument's name from the tool's own schema.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ToolRefusal {
    /// A private window is in front.
    Private,
    /// The feature is switched off.
    Disabled,
    /// The arguments are not valid.
    Invalid,
    /// One argument, named here, is missing or not valid.
    Argument(&'static str),
    /// The thing asked for does not exist.
    NotFound,
    /// The tool cannot run on this computer now.
    Unavailable,
    /// The result would pass its bound.
    TooLarge,
    /// A file field: only the person picks the file.
    PersonPicksFile,
    /// The thing exists, but this cannot be done with it; the text says why.
    Because(&'static str),
}

impl ToolRefusal {
    /// A closed sentence for the model.
    pub fn message(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Private => "This tool is not available in a private window.",
            Self::Disabled => "This tool is switched off in Settings.",
            Self::Invalid => "The arguments of this call are not valid.",
            Self::Argument(name) => {
                return Cow::Owned(format!(
                "The argument `{name}` is missing or not valid. Check the schema and call again."
            ))
            }
            Self::Because(why) => why,
            Self::NotFound => "What this call names was not found.",
            Self::Unavailable => "This tool is not available on this computer right now.",
            Self::TooLarge => "The result is too large to return.",
            Self::PersonPicksFile => {
                "The person has to press this button and pick the file. Afterwards read the page \
again; wait_text with the file name works."
            }
        })
    }

    /// The closed code for the card and the log; never an argument's name.
    pub fn reason_code(self) -> &'static str {
        match self {
            Self::Private => "private_window",
            Self::Disabled => "disabled",
            Self::Invalid => "invalid",
            Self::Argument(_) => "argument",
            Self::NotFound => "not_found",
            Self::Unavailable => "unavailable",
            Self::TooLarge => "too_large",
            Self::PersonPicksFile => "person_picks_file",
            Self::Because(_) => "not_possible",
        }
    }
}

/// The tools the desktop offers. `preview` validates the arguments and has no
/// effect. `run` is called only after the permission decision allowed it, with
/// the same request that was previewed.
pub trait AppTools: Send + Sync {
    /// Every tool offered, with its source and risk class.
    fn specs(&self) -> Vec<ToolSpec>;

    /// The group rows of these tools; without any, every tool is offered by
    /// its own name.
    fn rows(&self) -> &'static [Row] {
        &[]
    }

    /// The id of the mail account a `mail_send` request leaves from, also
    /// when it names none. `None` when it cannot be told. No effect.
    fn sending_account<'a>(&'a self, _request: &'a ToolRequest) -> BoxFuture<'a, Option<String>> {
        Box::pin(async { None })
    }

    /// Validates `request` and describes what it would do. No effect.
    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>>;

    /// Does what `request` asks. Only called once the decision allowed it.
    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>>;
}

/// The tools of a service that was given none: there are no tools.
pub struct NoAppTools;

impl AppTools for NoAppTools {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    fn preview<'a>(
        &'a self,
        _request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async { Err(ToolRefusal::NotFound) })
    }

    fn run<'a>(
        &'a self,
        _request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async { Err(ToolRefusal::NotFound) })
    }
}

/// The error of an optional argument that is present but not valid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BadArgument;

/// Whether `args` is an object whose keys are all in `allowed`.
pub fn only_keys(args: &Value, allowed: &[&str]) -> bool {
    args.as_object()
        .is_some_and(|object| object.keys().all(|key| allowed.contains(&key.as_str())))
}

fn clean_text(text: &str, max_chars: usize) -> Option<String> {
    let text = text.trim();
    let length = text.chars().count();
    let controls = text
        .chars()
        .any(|ch| ch.is_control() && ch != '\n' && ch != '\t');
    ((1..=max_chars).contains(&length) && !controls).then(|| text.to_owned())
}

/// The string at `key`, trimmed, of 1 to `max_chars` characters with no control
/// character except a line break or a tab. `None` for anything else.
pub fn str_arg(args: &Value, key: &str, max_chars: usize) -> Option<String> {
    clean_text(args.get(key)?.as_str()?, max_chars)
}

/// Like [`str_arg`] for an optional argument: absent or `null` is `Ok(None)`, a
/// valid string is `Ok(Some(..))`, anything else is an error.
pub fn opt_str_arg(
    args: &Value,
    key: &str,
    max_chars: usize,
) -> Result<Option<String>, BadArgument> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => clean_text(text, max_chars).map(Some).ok_or(BadArgument),
        Some(_) => Err(BadArgument),
    }
}

/// The whole number at `key` within `min..=max`.
pub fn uint_arg(args: &Value, key: &str, min: u64, max: u64) -> Option<u64> {
    args.get(key)?
        .as_u64()
        .filter(|number| (min..=max).contains(number))
}

/// The boolean at `key`.
pub fn bool_arg(args: &Value, key: &str) -> Option<bool> {
    args.get(key)?.as_bool()
}

/// `text` cut to at most `max_bytes` bytes on a character boundary.
pub fn cut(text: &str, max_bytes: usize) -> String {
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_keys_refuses_an_extra_key_and_a_non_object() {
        assert!(only_keys(&json!({"a": 1}), &["a", "b"]));
        assert!(only_keys(&json!({}), &["a"]));
        assert!(!only_keys(&json!({"a": 1, "c": 2}), &["a", "b"]));
        assert!(!only_keys(&json!([1]), &["a"]));
        assert!(!only_keys(&json!("a"), &["a"]));
        assert!(!only_keys(&Value::Null, &["a"]));
    }

    #[test]
    fn only_the_reads_are_looks_and_a_new_preview_counts_nothing() {
        assert!(Risk::Read.is_look());
        assert!(Risk::ReadPrivate.is_look());
        for risk in [Risk::Change, Risk::Destructive, Risk::Outward] {
            assert!(!risk.is_look(), "{risk:?}");
        }
        assert_eq!(ToolPreview::default().items, 0);
    }

    #[test]
    fn str_arg_refuses_empty_control_long_and_non_strings() {
        assert_eq!(
            str_arg(&json!({"k": "  hello  "}), "k", 10).as_deref(),
            Some("hello")
        );
        assert_eq!(
            str_arg(&json!({"k": "a\nb\tc"}), "k", 10).as_deref(),
            Some("a\nb\tc")
        );
        for bad in [
            json!({"k": ""}),
            json!({"k": "   "}),
            json!({"k": "a\u{7}b"}),
            json!({"k": "a\rb"}),
            json!({"k": "x".repeat(11)}),
            json!({"k": 5}),
            json!({"k": null}),
            json!({}),
        ] {
            assert_eq!(str_arg(&bad, "k", 10), None, "{bad}");
        }
        // Characters, not bytes, count.
        assert!(str_arg(&json!({"k": "é".repeat(10)}), "k", 10).is_some());
    }

    #[test]
    fn opt_str_arg_separates_absent_from_invalid() {
        assert_eq!(opt_str_arg(&json!({}), "k", 5), Ok(None));
        assert_eq!(opt_str_arg(&json!({"k": null}), "k", 5), Ok(None));
        assert_eq!(
            opt_str_arg(&json!({"k": "hi"}), "k", 5),
            Ok(Some("hi".into()))
        );
        for bad in [
            json!({"k": ""}),
            json!({"k": "toolongvalue"}),
            json!({"k": 1}),
            json!({"k": "a\u{0}b"}),
        ] {
            assert_eq!(opt_str_arg(&bad, "k", 5), Err(BadArgument), "{bad}");
        }
    }

    #[test]
    fn uint_arg_refuses_out_of_range_and_wrong_types() {
        assert_eq!(uint_arg(&json!({"n": 5}), "n", 1, 10), Some(5));
        assert_eq!(uint_arg(&json!({"n": 1}), "n", 1, 10), Some(1));
        assert_eq!(uint_arg(&json!({"n": 10}), "n", 1, 10), Some(10));
        for bad in [
            json!({"n": 0}),
            json!({"n": 11}),
            json!({"n": "5"}),
            json!({"n": -3}),
            json!({"n": 2.5}),
            json!({"n": null}),
            json!({}),
        ] {
            assert_eq!(uint_arg(&bad, "n", 1, 10), None, "{bad}");
        }
    }

    #[test]
    fn bool_arg_reads_only_booleans() {
        assert_eq!(bool_arg(&json!({"b": true}), "b"), Some(true));
        assert_eq!(bool_arg(&json!({"b": false}), "b"), Some(false));
        assert_eq!(bool_arg(&json!({"b": "true"}), "b"), None);
        assert_eq!(bool_arg(&json!({"b": 1}), "b"), None);
        assert_eq!(bool_arg(&json!({}), "b"), None);
    }

    #[test]
    fn cut_never_splits_a_multibyte_character() {
        let text = "aé😀z";
        assert_eq!(cut(text, 0), "");
        assert_eq!(cut(text, 1), "a");
        assert_eq!(cut(text, 2), "a", "the two bytes of é do not fit in 2");
        assert_eq!(cut(text, 3), "aé");
        assert_eq!(cut(text, 6), "aé", "the emoji needs 4 bytes");
        assert_eq!(cut(text, 7), "aé😀");
        assert_eq!(cut(text, 100), text);
    }

    #[test]
    fn every_refusal_has_its_own_non_empty_sentence() {
        let all = [
            ToolRefusal::Private,
            ToolRefusal::Disabled,
            ToolRefusal::Invalid,
            ToolRefusal::Argument("uid"),
            ToolRefusal::NotFound,
            ToolRefusal::Unavailable,
            ToolRefusal::TooLarge,
            ToolRefusal::PersonPicksFile,
        ];
        let mut seen = std::collections::HashSet::new();
        for refusal in all {
            let sentence = refusal.message();
            assert!(!sentence.is_empty());
            assert!(seen.insert(sentence.clone()), "{sentence} repeats");
        }
    }

    #[test]
    fn an_argument_refusal_names_the_argument_and_its_code_does_not() {
        let refusal = ToolRefusal::Argument("to_folder");
        assert_eq!(
            refusal.message(),
            "The argument `to_folder` is missing or not valid. Check the schema and call again."
        );
        assert_eq!(refusal.reason_code(), "argument");
    }

    #[test]
    fn no_app_tools_has_no_specs_and_refuses_every_call() {
        let tools = NoAppTools;
        assert!(tools.specs().is_empty());
        let request = ToolRequest {
            profile: ProfileId::generate(),
            space: "s".into(),
            conversation: "c".into(),
            name: "mail_read".into(),
            args: json!({}),
            done: Default::default(),
            changed: Default::default(),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        assert_eq!(
            runtime.block_on(tools.preview(&request)),
            Err(ToolRefusal::NotFound)
        );
        assert_eq!(
            runtime.block_on(tools.run(&request)),
            Err(ToolRefusal::NotFound)
        );
    }
}
