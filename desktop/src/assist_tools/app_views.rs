//! Views of the app for Ask Zephium and outside AI apps (`docs/fork-ai-tools.md`):
//! `app_open` shows the browse page or one full page (mail, calendar, work, notes,
//! tasks, history, downloads, settings), with the same `Command::ShowBrowserPage`
//! the `browser.*` commands send. A view of a feature switched off in Settings is
//! refused as disabled. Bookmarks are not offered: the shell has no `BrowserPage`
//! for them (the bookmarks panel is a frame event, `tool.bookmarks`).

use serde_json::{json, Value};
use tauri::Manager as _;
use zephium_app::{BrowserPage, Command};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{feature_gate, private_now, spec};

const OPEN: &str = "app_open";
/// Longest view name asked for, in characters.
const MAX_VIEW_CHARS: usize = 32;

/// The views `app_open` shows, each with the page it shows; `None` is the browse
/// page, which goes back to the browser.
const VIEWS: &[(&str, Option<BrowserPage>)] = &[
    ("browse", None),
    ("mail", Some(BrowserPage::Mail)),
    ("calendar", Some(BrowserPage::Calendar)),
    ("work", Some(BrowserPage::Work)),
    ("notes", Some(BrowserPage::Notes)),
    ("tasks", Some(BrowserPage::Tasks)),
    ("history", Some(BrowserPage::History)),
    ("downloads", Some(BrowserPage::Downloads)),
    ("settings", Some(BrowserPage::Settings)),
];

/// The view name and page `app_open` is asked for. A name that is not in
/// [`VIEWS`] is refused as the argument `view`.
fn parse_open(args: &Value) -> Result<(&'static str, Option<BrowserPage>), ToolRefusal> {
    if !only_keys(args, &["view"]) {
        return Err(ToolRefusal::Invalid);
    }
    let asked = str_arg(args, "view", MAX_VIEW_CHARS).ok_or(ToolRefusal::Argument("view"))?;
    VIEWS
        .iter()
        .find(|(name, _)| *name == asked)
        .map(|(name, page)| (*name, *page))
        .ok_or(ToolRefusal::Argument("view"))
}

/// [`parse_open`] with the feature gate: a view of a feature switched off in
/// Settings (`BrowserPage::feature`) is refused as disabled.
fn open_of(
    args: &Value,
    stored: impl Fn(&str) -> Option<String>,
) -> Result<(&'static str, Option<BrowserPage>), ToolRefusal> {
    let (name, page) = parse_open(args)?;
    if let Some(feature) = page.and_then(BrowserPage::feature) {
        feature_gate(zephium_core::preferences::feature_enabled(stored, feature))?;
    }
    Ok((name, page))
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let names: Vec<&str> = VIEWS.iter().map(|(name, _)| *name).collect();
    vec![spec(
        OPEN,
        "Open a view of the app: browse, mail, calendar, work, notes, tasks, history, downloads or settings. A view of a feature switched off in Settings cannot be opened.",
        json!({
            "view": {
                "type": "string",
                "enum": names,
                "description": "The view to open; browse goes back to the browser."
            }
        }),
        &["view"],
        Source::Browser,
        Risk::Change,
    )]
}

pub(super) const ROWS: &[Row] = &[Row {
    group: "app_control",
    action: "open",
    inner: OPEN,
    outside: false,
}];

pub(crate) struct AppViewsTools {
    app: tauri::AppHandle,
}

impl AppViewsTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl AppTools for AppViewsTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            if request.name != OPEN {
                return Err(ToolRefusal::Invalid);
            }
            let (view, _) = open_of(&request.args, crate::app_setting)?;
            Ok(ToolPreview {
                label: "Open a view".to_owned(),
                rows: vec![("View".to_owned(), view.to_owned())],
                body: None,
                items: 0,
            })
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            if request.name != OPEN {
                return Err(ToolRefusal::Invalid);
            }
            let (view, page) = open_of(&request.args, crate::app_setting)?;
            let shell = self
                .app
                .try_state::<zephium_app::Handle>()
                .ok_or(ToolRefusal::Unavailable)?;
            if !crate::dispatch_operation(&self.app, &shell, Command::ShowBrowserPage(page))
                .accepted
            {
                return Err(ToolRefusal::Unavailable);
            }
            Ok(ToolOutput {
                content: format!("Showed the {view} view."),
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(view: &str) -> Value {
        json!({ "view": view })
    }

    fn nothing_stored(_: &str) -> Option<String> {
        None
    }

    /// Every setting of a feature is off except the one named.
    fn only_off(setting: &'static str) -> impl Fn(&str) -> Option<String> {
        move |key: &str| (key == setting).then(|| "false".to_owned())
    }

    #[test]
    fn every_view_shows_its_own_page() {
        for (view, page) in [
            ("browse", None),
            ("mail", Some(BrowserPage::Mail)),
            ("calendar", Some(BrowserPage::Calendar)),
            ("work", Some(BrowserPage::Work)),
            ("notes", Some(BrowserPage::Notes)),
            ("tasks", Some(BrowserPage::Tasks)),
            ("history", Some(BrowserPage::History)),
            ("downloads", Some(BrowserPage::Downloads)),
            ("settings", Some(BrowserPage::Settings)),
        ] {
            assert_eq!(
                open_of(&open(view), nothing_stored),
                Ok((view, page)),
                "{view}"
            );
        }
        assert_eq!(VIEWS.len(), 9);
    }

    #[test]
    fn a_view_of_a_switched_off_feature_is_refused_as_disabled() {
        for (view, setting) in [
            ("mail", "mail.enabled"),
            ("calendar", "calendar.enabled"),
            ("work", "work.enabled"),
            ("notes", "notes.enabled"),
            ("tasks", "tasks.enabled"),
        ] {
            assert_eq!(
                open_of(&open(view), only_off(setting)),
                Err(ToolRefusal::Disabled),
                "{view}"
            );
        }
    }

    #[test]
    fn views_without_a_feature_open_even_when_every_feature_is_off() {
        let all_off = |key: &str| key.ends_with(".enabled").then(|| "false".to_owned());
        for view in ["browse", "history", "downloads", "settings"] {
            assert!(open_of(&open(view), all_off).is_ok(), "{view}");
        }
        assert_eq!(open_of(&open("mail"), all_off), Err(ToolRefusal::Disabled));
    }

    #[test]
    fn arguments_are_closed_and_a_view_must_be_one_of_the_list() {
        assert_eq!(parse_open(&json!({})), Err(ToolRefusal::Argument("view")));
        assert_eq!(parse_open(&open("")), Err(ToolRefusal::Argument("view")));
        assert_eq!(
            parse_open(&json!({"view": 5})),
            Err(ToolRefusal::Argument("view"))
        );
        assert_eq!(
            parse_open(&json!({"view": null})),
            Err(ToolRefusal::Argument("view"))
        );
        assert_eq!(
            parse_open(&open(&"x".repeat(40))),
            Err(ToolRefusal::Argument("view"))
        );
        for view in ["bookmarks", "Mail", "inbox", "ask", "pdf"] {
            assert_eq!(
                parse_open(&open(view)),
                Err(ToolRefusal::Argument("view")),
                "{view}"
            );
        }
        assert_eq!(
            parse_open(&json!({"view": "mail", "extra": 1})),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(parse_open(&Value::Null), Err(ToolRefusal::Invalid));
    }

    #[test]
    fn a_padded_view_name_is_trimmed() {
        assert_eq!(
            parse_open(&open("  calendar ")),
            Ok(("calendar", Some(BrowserPage::Calendar)))
        );
    }

    #[test]
    fn app_open_is_a_closed_change_in_the_browser_source() {
        let specs = tool_specs();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].def.name, OPEN);
        assert_eq!(specs[0].risk, Risk::Change);
        assert_eq!(specs[0].source, Source::Browser);
        assert_eq!(specs[0].def.schema["additionalProperties"], json!(false));
        assert_eq!(specs[0].def.schema["required"], json!(["view"]));
        assert_eq!(
            specs[0].def.schema["properties"]["view"]["enum"]
                .as_array()
                .map(Vec::len),
            Some(VIEWS.len())
        );
    }

    #[test]
    fn the_row_puts_app_open_in_app_control_for_ask_only() {
        assert_eq!(ROWS.len(), 1);
        assert_eq!(ROWS[0].group, "app_control");
        assert_eq!(ROWS[0].action, "open");
        assert_eq!(ROWS[0].inner, OPEN);
        assert!(!ROWS[0].outside);
    }
}
