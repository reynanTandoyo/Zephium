//! Settings tools for Ask Zephium (T-565): `settings_read` and
//! `settings_change` over an explicit allowlist of appearance and behaviour
//! keys (`docs/fork-ask-zephium.md`, D11). Anything else (every `assist.*`,
//! `ai.*`, `mail.*`, `permissions.*`, `network.*`, `privacy.*`, `blocker.*`,
//! `updates.*` and `notice.*` key, `search.custom-url`, an unknown key) is
//! refused as invalid for both tools, and a value must pass the same
//! `zephium_core::preferences::value_allowed` check as the Settings page. A
//! change goes through the shell's own setting command, so its side effects
//! run.

use std::sync::Arc;

use serde_json::{json, Value};
use zephium_core::ports::store::Store as _;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::UndoAction;

use super::common::{join_bounded, one_line, private_now, spec};

const READ: &str = "settings_read";
const CHANGE: &str = "settings_change";
/// Most keys one `settings_read` names.
const MAX_KEYS: usize = 20;
/// Longest value, in characters.
const MAX_VALUE_CHARS: usize = 256;

/// The settings Ask may read and change, and nothing else.
pub(crate) const ASK_MAY_USE: &[&str] = &[
    "appearance",
    "ui.accent",
    "ui.material",
    "ui.reduce-motion",
    "ui.density",
    "ui.text-size",
    "ui.contrast",
    "ui.theme",
    "ui.font",
    "ui.font-size",
    "ui.language",
    "ui.time-format",
    "ui.date-format",
    "ui.week-start",
    "ui.newtab-greeting",
    "ui.newtab-clock",
    "ui.newtab-clock-format",
    "ui.newtab-dim",
    "ui.newtab-wordmark",
    "ui.newtab-focus",
    "ui.newtab-tasks",
    "tabs.new-position",
    "tabs.after-close",
    "tabs.close-button",
    "sidebar.mode",
    "calendar.work_days",
    "calendar.work_start",
    "calendar.work_end",
    "calendar.default_reminder",
    "focus.minutes",
    "focus.breaks",
    "focus.goal",
];

/// The allowlisted key `key` names, as the one static string, when it is both
/// on the list and a key the app knows.
fn allowed_key(key: &str) -> Option<&'static str> {
    ASK_MAY_USE
        .iter()
        .copied()
        .find(|allowed| *allowed == key)
        .filter(|allowed| zephium_core::preferences::KEYS.contains(allowed))
}

/// The keys `settings_read` is asked for, or all of them.
pub(super) fn parse_read(args: &Value) -> Result<Vec<&'static str>, ToolRefusal> {
    if !only_keys(args, &["keys"]) {
        return Err(ToolRefusal::Invalid);
    }
    let all = || {
        ASK_MAY_USE
            .iter()
            .copied()
            .filter(|key| zephium_core::preferences::KEYS.contains(key))
            .collect()
    };
    match args.get("keys") {
        None | Some(Value::Null) => Ok(all()),
        Some(Value::Array(asked)) => {
            if asked.is_empty() || asked.len() > MAX_KEYS {
                return Err(ToolRefusal::Argument("keys"));
            }
            let mut keys: Vec<&'static str> = Vec::new();
            for key in asked {
                let key = key
                    .as_str()
                    .and_then(allowed_key)
                    .ok_or(ToolRefusal::Argument("keys"))?;
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            Ok(keys)
        }
        Some(_) => Err(ToolRefusal::Argument("keys")),
    }
}

/// A value as the setting store holds it: a string, a boolean or a whole
/// number, on one line.
fn value_text(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) if number.is_u64() || number.is_i64() => number.to_string(),
        _ => return None,
    };
    (text.chars().count() <= MAX_VALUE_CHARS && !text.chars().any(char::is_control)).then_some(text)
}

/// The key and value of `settings_change`, both checked.
pub(super) fn parse_change(args: &Value) -> Result<(&'static str, String), ToolRefusal> {
    if !only_keys(args, &["key", "value"]) {
        return Err(ToolRefusal::Invalid);
    }
    let key = str_arg(args, "key", 64)
        .as_deref()
        .and_then(allowed_key)
        .ok_or(ToolRefusal::Argument("key"))?;
    let value = args
        .get("value")
        .and_then(value_text)
        .ok_or(ToolRefusal::Argument("value"))?;
    if !zephium_core::preferences::value_allowed(key, &value) {
        return Err(ToolRefusal::Argument("value"));
    }
    Ok((key, value))
}

/// `key = value` lines; a key never set shows `(default)`.
fn read_text(keys: &[&str], lookup: impl Fn(&str) -> Option<String>) -> String {
    let lines: Vec<String> = keys
        .iter()
        .map(|key| {
            let value = lookup(key).map_or_else(|| "(default)".to_owned(), |v| one_line(&v, 100));
            format!("{key} = {value}")
        })
        .collect();
    join_bounded(&lines)
}

fn shown(value: Option<String>) -> String {
    value.map_or_else(|| "(default)".to_owned(), |v| one_line(&v, 100))
}

/// The card of a setting change: the setting, its value now and the new value.
/// A change is one thing for the amount limit.
fn change_preview(key: &str, value: &str, current: Option<String>) -> ToolPreview {
    ToolPreview {
        label: "Change a setting".to_owned(),
        rows: vec![
            ("Setting".to_owned(), key.to_owned()),
            ("From".to_owned(), shown(current)),
            ("To".to_owned(), one_line(value, 100)),
        ],
        body: None,
        items: 1,
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    vec![
        spec(
            READ,
            "Read appearance and behaviour settings (theme, accent, font, new tab page, tab behaviour, calendar working hours, focus timer). Other settings are not available.",
            json!({
                "keys": {
                    "type": "array",
                    "items": {"type": "string", "enum": ASK_MAY_USE},
                    "maxItems": MAX_KEYS,
                    "description": "Settings to read; all available ones when left out."
                }
            }),
            &[],
            Source::Settings,
            Risk::Read,
        ),
        spec(
            CHANGE,
            "Change one appearance or behaviour setting. Only the settings settings_read lists can be changed.",
            json!({
                "key": {"type": "string", "enum": ASK_MAY_USE},
                "value": {"type": "string", "maxLength": MAX_VALUE_CHARS, "description": "The new value, for example dark, true or 14."}
            }),
            &["key", "value"],
            Source::Settings,
            Risk::Change,
        ),
    ]
}

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "personal_find",
        action: "settings",
        inner: "settings_read",
        outside: false,
    },
    Row {
        group: "app_control",
        action: "change_setting",
        inner: "settings_change",
        outside: false,
    },
];

pub(crate) struct SettingsTools {
    app: tauri::AppHandle,
    store: Arc<zephium_store::SqliteStore>,
}

impl SettingsTools {
    pub(crate) fn new(app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { app, store }
    }

    fn preview_of(&self, tool: &str, args: &Value) -> Result<ToolPreview, ToolRefusal> {
        match tool {
            READ => {
                parse_read(args)?;
                Ok(ToolPreview {
                    label: "Read settings".to_owned(),
                    ..ToolPreview::default()
                })
            }
            CHANGE => {
                let (key, value) = parse_change(args)?;
                Ok(change_preview(key, &value, self.store.app_setting(key)))
            }
            _ => Err(ToolRefusal::Invalid),
        }
    }
}

impl AppTools for SettingsTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            self.preview_of(&request.name, &request.args)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            let mut undo = None;
            let content = match request.name.as_str() {
                READ => {
                    let keys = parse_read(&request.args)?;
                    let store = Arc::clone(&self.store);
                    tokio::task::spawn_blocking(move || {
                        read_text(&keys, |key| store.app_setting(key))
                    })
                    .await
                    .map_err(|_| ToolRefusal::Unavailable)?
                }
                CHANGE => {
                    let (key, value) = parse_change(&request.args)?;
                    let store = Arc::clone(&self.store);
                    let old = tokio::task::spawn_blocking(move || store.app_setting(key))
                        .await
                        .map_err(|_| ToolRefusal::Unavailable)?;
                    if !crate::apply_preference(&self.app, key, &value) {
                        return Err(ToolRefusal::Unavailable);
                    }
                    // A setting never stored has no value to write back.
                    undo = old.clone().map(|previous| UndoAction::SettingsChange {
                        key: key.to_owned(),
                        previous: Some(previous),
                    });
                    format!("{key}: {} -> {}", shown(old), one_line(&value, 100))
                }
                _ => return Err(ToolRefusal::Invalid),
            };
            Ok(ToolOutput { content, undo })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prefixes no Ask tool may ever reach.
    const FORBIDDEN: &[&str] = &[
        "assist.",
        "ai.",
        "mail.",
        "permissions.",
        "network.",
        "privacy.",
        "blocker.",
        "updates.",
        "notice.",
    ];

    #[test]
    fn every_allowed_key_is_a_known_key_and_none_is_a_security_key() {
        for key in ASK_MAY_USE {
            assert!(
                zephium_core::preferences::KEYS.contains(key),
                "{key} is not a known setting"
            );
            assert!(
                FORBIDDEN.iter().all(|prefix| !key.starts_with(prefix)),
                "{key} is a security or AI key"
            );
            assert_ne!(*key, "search.custom-url");
            assert_eq!(allowed_key(key), Some(*key));
        }
        assert_eq!(ASK_MAY_USE.len(), 32);
    }

    #[test]
    fn security_ai_mail_permission_and_network_keys_are_refused_for_read_and_change() {
        for key in [
            "assist.auto_send_email",
            "assist.auto_send_accounts",
            "assist.permission_mode",
            "assist.sandbox_python",
            "ai.enabled",
            "mail.enabled",
            "permissions.default.camera",
            "network.proxy",
            "privacy.smartscreen",
            "blocker.list.annoyances",
            "updates.channel",
            "notice.x",
            "search.custom-url",
            "work.enabled",
            "nonsense",
            "",
            "ui.theme ",
            "UI.THEME",
        ] {
            // `ui.theme ` is trimmed to an allowed key, so its refusal is the value.
            let named = if key == "ui.theme " { "value" } else { "key" };
            assert_eq!(
                parse_change(&json!({"key": key, "value": "true"})),
                Err(ToolRefusal::Argument(named)),
                "change {key:?}"
            );
            assert_eq!(
                parse_read(&json!({"keys": [key]})),
                Err(ToolRefusal::Argument("keys")),
                "read {key:?}"
            );
            // A forbidden key hidden among allowed ones refuses the whole call.
            assert_eq!(
                parse_read(&json!({"keys": ["appearance", key]})),
                Err(ToolRefusal::Argument("keys")),
                "read mixed {key:?}"
            );
        }
    }

    #[test]
    fn a_read_without_keys_names_only_allowlisted_keys() {
        let keys = parse_read(&json!({})).unwrap();
        assert_eq!(keys.len(), ASK_MAY_USE.len());
        assert!(keys.iter().all(|key| ASK_MAY_USE.contains(key)));
        let text = read_text(&keys, |_| None);
        for line in text.lines() {
            let key = line.split(" = ").next().unwrap();
            assert!(ASK_MAY_USE.contains(&key), "{key}");
            assert!(line.ends_with("(default)"));
        }
        assert_eq!(parse_read(&Value::Null), Err(ToolRefusal::Invalid));
    }

    #[test]
    fn read_arguments_are_bounded() {
        assert_eq!(
            parse_read(&json!({"keys": ["appearance", "appearance"]})),
            Ok(vec!["appearance"])
        );
        assert_eq!(
            parse_read(&json!({"keys": []})),
            Err(ToolRefusal::Argument("keys"))
        );
        let twenty_one: Vec<&str> = ASK_MAY_USE.iter().copied().take(21).collect();
        assert_eq!(
            parse_read(&json!({"keys": twenty_one})),
            Err(ToolRefusal::Argument("keys"))
        );
        assert_eq!(
            parse_read(&json!({"keys": "appearance"})),
            Err(ToolRefusal::Argument("keys"))
        );
        assert_eq!(
            parse_read(&json!({"keys": [5]})),
            Err(ToolRefusal::Argument("keys"))
        );
        assert_eq!(
            parse_read(&json!({"keys": ["appearance"], "extra": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_change_takes_a_value_the_settings_page_accepts_and_nothing_else() {
        assert_eq!(
            parse_change(&json!({"key": "appearance", "value": "dark"})),
            Ok(("appearance", "dark".to_owned()))
        );
        assert_eq!(
            parse_change(&json!({"key": "ui.reduce-motion", "value": true})),
            Ok(("ui.reduce-motion", "true".to_owned()))
        );
        for (bad, refusal) in [
            (
                json!({"key": "appearance", "value": "purple"}),
                ToolRefusal::Argument("value"),
            ),
            (
                json!({"key": "appearance", "value": ""}),
                ToolRefusal::Argument("value"),
            ),
            (
                json!({"key": "appearance", "value": "dark\n"}),
                ToolRefusal::Argument("value"),
            ),
            (json!({"key": "appearance"}), ToolRefusal::Argument("value")),
            (
                json!({"key": "appearance", "value": ["dark"]}),
                ToolRefusal::Argument("value"),
            ),
            (
                json!({"key": "appearance", "value": null}),
                ToolRefusal::Argument("value"),
            ),
            (
                json!({"key": "appearance", "value": 1.5}),
                ToolRefusal::Argument("value"),
            ),
            (
                json!({"key": "appearance", "value": "x".repeat(300)}),
                ToolRefusal::Argument("value"),
            ),
            (
                json!({"key": "ui.reduce-motion", "value": "yes"}),
                ToolRefusal::Argument("value"),
            ),
            (json!({"value": "dark"}), ToolRefusal::Argument("key")),
            (
                json!({"key": "appearance", "value": "dark", "also": "ai.enabled"}),
                ToolRefusal::Invalid,
            ),
        ] {
            assert_eq!(parse_change(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn a_setting_change_counts_one_and_shows_the_old_value() {
        let card = change_preview("appearance", "dark", Some("light".to_owned()));
        assert_eq!(card.items, 1);
        assert_eq!(card.rows[1], ("From".to_owned(), "light".to_owned()));
        assert_eq!(card.rows[2], ("To".to_owned(), "dark".to_owned()));
        assert_eq!(
            change_preview("appearance", "dark", None).rows[1].1,
            "(default)"
        );
        let specs = tool_specs();
        assert!(specs[0].risk.is_look());
        assert!(!specs[1].risk.is_look());
    }

    #[test]
    fn both_tools_are_closed_and_classed() {
        let specs = tool_specs();
        assert_eq!(specs[0].risk, Risk::Read);
        assert_eq!(specs[1].risk, Risk::Change);
        for tool in &specs {
            assert_eq!(tool.source, Source::Settings);
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        }
    }
}
