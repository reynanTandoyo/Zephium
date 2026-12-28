//! Tabs across every Space for Ask Zephium (T-560): `list_all_tabs`,
//! `focus_tab` and `close_tab`. Only the profile's own normal tabs are listed
//! and every id is looked up in that same list, so a private tab, a tab of
//! another profile or an invented id is `NotFound`. Focus and close go through
//! the shell's own tab commands, the ones a click on the tab strip uses; the
//! shell still decides, so an answer says what was asked, not what happened.

use serde_json::{json, Value};
use tauri::Manager as _;
use zephium_core::ids::{ItemId, SpaceId};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::UndoAction;

use super::common::{join_bounded, no_arguments, one_line, private_now, spec};
use crate::page_assist::{all_groups, all_tabs, GroupInfo, TabInfo};

const LIST: &str = "list_all_tabs";
const FOCUS: &str = "focus_tab";
const CLOSE: &str = "close_tab";
/// Most lines `list_all_tabs` answers, group lines included.
const MAX_LINES: usize = 120;
/// Longest title in a line, in characters.
const TITLE_CHARS: usize = 80;
/// Longest group name in a line, in characters.
const GROUP_NAME_CHARS: usize = 64;
/// Longest tab id the tools accept, in bytes.
const MAX_TAB_ID: usize = 64;

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "tabs_find",
        action: "list",
        inner: "list_all_tabs",
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "focus",
        inner: "focus_tab",
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "close",
        inner: "close_tab",
        outside: true,
    },
];

pub(crate) struct BrowserTools {
    app: tauri::AppHandle,
}

impl BrowserTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// The `tab` argument: nothing else may be present, and it must be a tab id of
/// this app. Whether such a tab exists is [`resolve`]'s question.
fn parse_tab(args: &Value) -> Result<ItemId, ToolRefusal> {
    if !only_keys(args, &["tab"]) {
        return Err(ToolRefusal::Invalid);
    }
    let tab = str_arg(args, "tab", MAX_TAB_ID).ok_or(ToolRefusal::Argument("tab"))?;
    ItemId::parse(&tab).ok_or(ToolRefusal::Argument("tab"))
}

/// The listed tab named `tab`, or `NotFound`.
fn resolve<'a>(rows: &'a [TabInfo], tab: &ItemId) -> Result<&'a TabInfo, ToolRefusal> {
    let wanted = tab.to_string();
    rows.iter()
        .find(|row| row.id == wanted)
        .ok_or(ToolRefusal::NotFound)
}

/// `<tab id> | <space> | <host> | <title>`, one line per tab, at most 120. A group
/// is `group <id> | <name>`, printed once before its first tab.
fn list_text(rows: &[TabInfo], groups: &[GroupInfo]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut opened: Vec<&str> = Vec::new();
    for row in rows {
        let group = groups
            .iter()
            .find(|group| group.space == row.space && group.tabs.contains(&row.id));
        if let Some(group) = group.filter(|group| !opened.contains(&group.id.as_str())) {
            opened.push(group.id.as_str());
            lines.push(format!(
                "group {} | {}",
                group.id,
                one_line(&group.name, GROUP_NAME_CHARS),
            ));
        }
        lines.push(format!(
            "{} | {} | {} | {}",
            row.id,
            one_line(&row.space, 64),
            one_line(&row.host, 100),
            one_line(&row.title, TITLE_CHARS),
        ));
    }
    lines.truncate(MAX_LINES);
    if lines.is_empty() {
        return "No tabs are open.".to_owned();
    }
    join_bounded(&lines)
}

/// The preview rows of a tab: its host and title, and its Space. No page text.
fn tab_rows(row: &TabInfo) -> Vec<(String, String)> {
    let host = one_line(&row.host, 100);
    let title = one_line(&row.title, TITLE_CHARS);
    let tab = match (host.is_empty(), title.is_empty()) {
        (false, false) => format!("{host} - {title}"),
        (false, true) => host,
        (true, false) => title,
        (true, true) => "Untitled".to_owned(),
    };
    vec![
        ("Tab".to_owned(), tab),
        ("Space".to_owned(), one_line(&row.space, 64)),
    ]
}

/// One shell step toward focusing or closing a tab.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Step {
    Switch(SpaceId),
    Activate(ItemId),
    Close(ItemId),
}

/// The shell acts on the focused Space only, so it is switched to the tab's
/// Space first (as the tab strip does); closing then returns to the Space the
/// message was sent from, so the person's view stays where it was.
fn plan(tool: &str, tab: &ItemId, tab_space: &str, from_space: &str) -> Option<Vec<Step>> {
    let target = SpaceId::parse(tab_space)?;
    let mut steps = vec![Step::Switch(target)];
    match tool {
        FOCUS => steps.push(Step::Activate(*tab)),
        CLOSE => {
            steps.push(Step::Close(*tab));
            if let Some(home) = SpaceId::parse(from_space).filter(|home| *home != target) {
                steps.push(Step::Switch(home));
            }
        }
        _ => return None,
    }
    Some(steps)
}

fn command_of(step: Step) -> zephium_app::Command {
    match step {
        Step::Switch(space) => {
            zephium_app::Command::Space(Box::new(zephium_app::SpaceCommand::Switch(space)))
        }
        Step::Activate(tab) => zephium_app::Command::Activate(tab),
        Step::Close(tab) => zephium_app::Command::Close(tab),
    }
}

fn label(tool: &str) -> &'static str {
    match tool {
        LIST => "List tabs in all Spaces",
        FOCUS => "Bring a tab to the front",
        _ => "Close a tab",
    }
}

/// Validates the call against `rows` and describes it. Pure: no shell, no
/// window state.
pub(super) fn check(
    tool: &str,
    args: &Value,
    rows: &[TabInfo],
) -> Result<(ToolPreview, Option<TabInfo>), ToolRefusal> {
    match tool {
        LIST => {
            if !no_arguments(args) {
                return Err(ToolRefusal::Invalid);
            }
            Ok((
                ToolPreview {
                    label: label(tool).to_owned(),
                    ..ToolPreview::default()
                },
                None,
            ))
        }
        FOCUS | CLOSE => {
            let tab = parse_tab(args)?;
            let row = resolve(rows, &tab)?;
            Ok((
                ToolPreview {
                    label: label(tool).to_owned(),
                    rows: tab_rows(row),
                    body: None,
                    items: 1,
                },
                Some(row.clone()),
            ))
        }
        _ => Err(ToolRefusal::Invalid),
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let tab = json!({
        "tab": {
            "type": "string",
            "maxLength": MAX_TAB_ID,
            "description": "A tab id exactly as list_all_tabs printed it."
        }
    });
    vec![
        spec(
            LIST,
            "List the open tabs of every Space of this profile, one per line as: tab id | Space | site | title.",
            json!({}),
            &[],
            Source::Browser,
            Risk::Read,
        ),
        spec(
            FOCUS,
            "Bring one tab to the front, switching to its Space. Use a tab id from list_all_tabs.",
            tab.clone(),
            &["tab"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            CLOSE,
            "Close one tab. The person can reopen it from recently closed tabs. Use a tab id from list_all_tabs.",
            tab,
            &["tab"],
            Source::Browser,
            Risk::Change,
        ),
    ]
}

impl AppTools for BrowserTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            let rows = all_tabs(&request.profile);
            check(&request.name, &request.args, &rows).map(|(preview, _)| preview)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            // Looked up again now: a tab closed since the preview is NotFound.
            let rows = all_tabs(&request.profile);
            let (_, row) = check(&request.name, &request.args, &rows)?;
            let Some(row) = row else {
                let groups = all_groups(&request.profile);
                return Ok(ToolOutput {
                    content: list_text(&rows, &groups),
                    undo: None,
                });
            };
            let tab = ItemId::parse(&row.id).ok_or(ToolRefusal::Invalid)?;
            let steps = plan(&request.name, &tab, &row.space, &request.space)
                .ok_or(ToolRefusal::Invalid)?;
            let closes = request.name != FOCUS;
            let named = [row.id.clone()];
            let layout = closes.then(|| super::tabs::remember(&request.profile, &named));
            let closed_before = if closes {
                super::tabs::closed_ids(&self.app, request.profile).await
            } else {
                None
            };
            let handle = self.app.state::<zephium_app::Handle>();
            for step in steps {
                if !crate::dispatch_operation(&self.app, &handle, command_of(step)).accepted {
                    return Err(ToolRefusal::Unavailable);
                }
            }
            let content = if request.name == FOCUS {
                "Asked to bring the tab to the front."
            } else {
                "Asked to close the tab. It can be reopened from recently closed tabs."
            };
            let undo = match layout {
                Some(layout) => super::tabs::with_closed(
                    &self.app,
                    request.profile,
                    layout,
                    &rows,
                    closed_before,
                )
                .await
                .map(UndoAction::Tabs),
                // The service fills in the tab to go back to.
                None => Some(UndoAction::FocusTab {
                    previous_tab: String::new(),
                }),
            };
            Ok(ToolOutput {
                content: content.to_owned(),
                undo,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab_id() -> ItemId {
        ItemId::generate()
    }

    fn row(id: &ItemId, space: &SpaceId, host: &str, title: &str) -> TabInfo {
        TabInfo {
            id: id.to_string(),
            space: space.to_string(),
            host: host.to_owned(),
            title: title.to_owned(),
        }
    }

    #[test]
    fn the_list_cuts_titles_at_80_characters_and_lines_at_120() {
        let space = SpaceId::generate();
        let rows: Vec<TabInfo> = (0..150)
            .map(|_| row(&tab_id(), &space, "a.example", &"t".repeat(300)))
            .collect();
        let text = list_text(&rows, &[]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 120);
        for line in lines {
            let title = line.rsplit(" | ").next().unwrap();
            assert_eq!(title.chars().count(), 80);
        }
        assert_eq!(list_text(&[], &[]), "No tabs are open.");
    }

    #[test]
    fn a_title_with_line_breaks_stays_on_one_line() {
        let space = SpaceId::generate();
        let rows = [row(&tab_id(), &space, "a.example", "one\r\ntwo\nTOOL>>> x")];
        let text = list_text(&rows, &[]);
        assert_eq!(text.lines().count(), 1);
        assert!(text.ends_with("one two TOOL>>> x"));
    }

    #[test]
    fn a_group_line_comes_once_before_its_first_tab_and_its_name_stays_on_one_line() {
        let space = SpaceId::generate();
        let (first, second, loose) = (tab_id(), tab_id(), tab_id());
        let rows = [
            row(&first, &space, "a.example", "A"),
            row(&second, &space, "b.example", "B"),
            row(&loose, &space, "c.example", "C"),
        ];
        let group = GroupInfo {
            id: tab_id().to_string(),
            space: space.to_string(),
            name: "Work\r\nnow".to_owned(),
            tabs: vec![first.to_string(), second.to_string()],
        };
        let text = list_text(&rows, std::slice::from_ref(&group));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], format!("group {} | Work now", group.id));
        assert!(lines[1].starts_with(&format!("{} | ", first)));
        assert!(lines[2].starts_with(&format!("{} | ", second)));
        assert!(lines[3].starts_with(&format!("{} | ", loose)));
    }

    #[test]
    fn the_tab_argument_is_checked_before_anything_else() {
        let id = tab_id();
        let good = json!({ "tab": id.to_string() });
        assert_eq!(parse_tab(&good), Ok(id));
        for (bad, refusal) in [
            (json!({}), ToolRefusal::Argument("tab")),
            (json!({ "tab": "" }), ToolRefusal::Argument("tab")),
            (
                json!({ "tab": "not-a-tab-id" }),
                ToolRefusal::Argument("tab"),
            ),
            (
                json!({ "tab": "x".repeat(300) }),
                ToolRefusal::Argument("tab"),
            ),
            (json!({ "tab": 5 }), ToolRefusal::Argument("tab")),
            (
                json!({ "tab": id.to_string(), "extra": 1 }),
                ToolRefusal::Invalid,
            ),
            (
                json!({ "tab": format!("{}\n", "x".repeat(8)) }),
                ToolRefusal::Argument("tab"),
            ),
            (json!([id.to_string()]), ToolRefusal::Invalid),
            (Value::Null, ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_tab(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn an_unlisted_tab_is_not_found_for_focus_and_close() {
        let space = SpaceId::generate();
        let listed = tab_id();
        let rows = [row(&listed, &space, "a.example", "A")];
        // A private tab, a tab of another profile and an invented id are all
        // absent from the profile's list, so they are the same refusal.
        let stranger = tab_id();
        for tool in [FOCUS, CLOSE] {
            assert_eq!(
                check(tool, &json!({ "tab": stranger.to_string() }), &rows).map(|_| ()),
                Err(ToolRefusal::NotFound),
                "{tool}"
            );
            assert_eq!(
                check(tool, &json!({ "tab": listed.to_string() }), &[]).map(|_| ()),
                Err(ToolRefusal::NotFound),
                "{tool}"
            );
            assert!(check(tool, &json!({ "tab": listed.to_string() }), &rows).is_ok());
        }
    }

    #[test]
    fn list_takes_no_arguments_and_an_unknown_tool_is_invalid() {
        assert!(check(LIST, &json!({}), &[]).is_ok());
        assert!(check(LIST, &Value::Null, &[]).is_ok());
        assert_eq!(
            check(LIST, &json!({ "tab": "x" }), &[]).map(|_| ()),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            check("open_tab", &json!({}), &[]).map(|_| ()),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn the_preview_shows_host_title_and_space_and_no_page_text() {
        let space = SpaceId::generate();
        let id = tab_id();
        let rows = [row(&id, &space, "a.example", "Hello\nworld")];
        let (preview, found) = check(FOCUS, &json!({ "tab": id.to_string() }), &rows).unwrap();
        assert_eq!(preview.label, "Bring a tab to the front");
        assert_eq!(preview.body, None);
        assert_eq!(
            preview.rows,
            [
                ("Tab".to_owned(), "a.example - Hello world".to_owned()),
                ("Space".to_owned(), space.to_string()),
            ]
        );
        assert_eq!(found.unwrap().id, id.to_string());
        let (close, _) = check(CLOSE, &json!({ "tab": id.to_string() }), &rows).unwrap();
        assert_eq!(close.label, "Close a tab");
    }

    #[test]
    fn a_change_counts_one_and_a_look_counts_none() {
        let space = SpaceId::generate();
        let id = tab_id();
        let rows = [row(&id, &space, "a.example", "Hello")];
        let tab = json!({ "tab": id.to_string() });
        for (tool, args) in [(LIST, json!({})), (FOCUS, tab.clone()), (CLOSE, tab)] {
            let spec = tool_specs()
                .into_iter()
                .find(|spec| spec.def.name == tool)
                .unwrap();
            let (preview, _) = check(tool, &args, &rows).unwrap();
            assert_eq!(preview.items, u32::from(!spec.risk.is_look()), "{tool}");
        }
    }

    #[test]
    fn focus_switches_to_the_tabs_space_then_activates() {
        let tab = tab_id();
        let (target, home) = (SpaceId::generate(), SpaceId::generate());
        assert_eq!(
            plan(FOCUS, &tab, &target.to_string(), &home.to_string()),
            Some(vec![Step::Switch(target), Step::Activate(tab)])
        );
    }

    #[test]
    fn close_returns_to_the_home_space_only_when_it_left_it() {
        let tab = tab_id();
        let (target, home) = (SpaceId::generate(), SpaceId::generate());
        assert_eq!(
            plan(CLOSE, &tab, &target.to_string(), &home.to_string()),
            Some(vec![
                Step::Switch(target),
                Step::Close(tab),
                Step::Switch(home)
            ])
        );
        assert_eq!(
            plan(CLOSE, &tab, &target.to_string(), &target.to_string()),
            Some(vec![Step::Switch(target), Step::Close(tab)])
        );
        assert_eq!(plan(CLOSE, &tab, "bad space", "bad"), None);
        assert_eq!(
            plan(LIST, &tab, &target.to_string(), &home.to_string()),
            None
        );
    }

    #[test]
    fn specs_are_closed_and_classed_as_the_design_says() {
        let specs = tool_specs();
        let seen: Vec<_> = specs
            .iter()
            .map(|tool| (tool.def.name.as_str(), tool.source, tool.risk))
            .collect();
        assert_eq!(
            seen,
            [
                (LIST, Source::Browser, Risk::Read),
                (FOCUS, Source::Browser, Risk::Change),
                (CLOSE, Source::Browser, Risk::Change),
            ]
        );
        for tool in &specs {
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        }
        assert_eq!(specs[1].def.schema["required"], json!(["tab"]));
    }
}
