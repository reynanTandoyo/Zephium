//! Actions on one tab for Ask Zephium and outside AI apps (`docs/fork-ai-tools.md`):
//! reload, back, forward, duplicate, mute, sleep, Essentials and split view, one tool
//! each, so the log names the action. A tab is named by the id `list_all_tabs` prints
//! (`browser.rs`). The shell acts on the focused Space only: split first shows a tab
//! of another Space in its Space; every other action is answered with the step to
//! take first (`focus_tab`). The shell still decides, so an answer says what was asked.

use serde_json::{json, Value};
use tauri::Manager as _;
use zephium_core::ids::{ItemId, SpaceId};
use zephium_core::split::Axis;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    bool_arg, only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{one_line, private_now, spec};
use crate::page_assist::{all_tabs, TabInfo};

const RELOAD: &str = "tab_reload";
const BACK: &str = "tab_back";
const FORWARD: &str = "tab_forward";
const DUPLICATE: &str = "tab_duplicate";
const MUTE: &str = "tab_mute";
const SLEEP: &str = "tab_sleep";
const ESSENTIAL: &str = "tab_essential";
const SPLIT: &str = "tab_split";
const UNSPLIT: &str = "tab_unsplit";
/// Every tool of this file.
const NAMES: &[&str] = &[
    RELOAD, BACK, FORWARD, DUPLICATE, MUTE, SLEEP, ESSENTIAL, SPLIT, UNSPLIT,
];
/// Longest tab id the tools accept, in bytes (as `browser.rs`).
const MAX_TAB_ID: usize = 64;
/// Longest title in a preview row, in characters (as `browser.rs`).
const TITLE_CHARS: usize = 80;
/// The answer for a tab of another Space: the shell acts on the Space in front only.
const OTHER_SPACE: &str =
    "That tab is in another Space. Use focus_tab with its tab id first, then call this tool again.";

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "tabs_change",
        action: "reload",
        inner: RELOAD,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "back",
        inner: BACK,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "forward",
        inner: FORWARD,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "duplicate",
        inner: DUPLICATE,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "mute",
        inner: MUTE,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "sleep",
        inner: SLEEP,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "essential",
        inner: ESSENTIAL,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "split",
        inner: SPLIT,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "unsplit",
        inner: UNSPLIT,
        outside: true,
    },
];

pub(crate) struct TabsTools {
    app: tauri::AppHandle,
}

impl TabsTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// Whether the tool takes `on` (mute and Essentials).
fn takes_on(tool: &str) -> bool {
    tool == MUTE || tool == ESSENTIAL
}

/// The `tab` argument, and `on` for mute and Essentials: nothing else may be present.
fn parse_call(tool: &str, args: &Value) -> Result<(ItemId, Option<bool>), ToolRefusal> {
    let keys: &[&str] = if takes_on(tool) {
        &["tab", "on"]
    } else {
        &["tab"]
    };
    if !only_keys(args, keys) {
        return Err(ToolRefusal::Invalid);
    }
    let tab = str_arg(args, "tab", MAX_TAB_ID).ok_or(ToolRefusal::Argument("tab"))?;
    let tab = ItemId::parse(&tab).ok_or(ToolRefusal::Argument("tab"))?;
    let on = if takes_on(tool) {
        Some(bool_arg(args, "on").ok_or(ToolRefusal::Argument("on"))?)
    } else {
        None
    };
    Ok((tab, on))
}

/// The listed tab named `tab`, or `NotFound`.
fn resolve<'a>(rows: &'a [TabInfo], tab: &ItemId) -> Result<&'a TabInfo, ToolRefusal> {
    let wanted = tab.to_string();
    rows.iter()
        .find(|row| row.id == wanted)
        .ok_or(ToolRefusal::NotFound)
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

/// The card title of a call.
fn label(tool: &str, on: Option<bool>) -> &'static str {
    match tool {
        RELOAD => "Reload a tab",
        BACK => "Go back in a tab",
        FORWARD => "Go forward in a tab",
        DUPLICATE => "Duplicate a tab",
        MUTE if on == Some(false) => "Unmute a tab",
        MUTE => "Mute a tab",
        SLEEP => "Put a tab to sleep",
        ESSENTIAL if on == Some(false) => "Take a tab out of Essentials",
        ESSENTIAL => "Keep a tab in Essentials",
        SPLIT => "Show a tab side by side",
        _ => "Take a tab out of the split view",
    }
}

/// What the answer says the call asked for. The service confirms nothing more.
fn answer(tool: &str, on: Option<bool>) -> &'static str {
    match tool {
        RELOAD => "Asked to reload the tab.",
        BACK => "Asked to go back in the tab.",
        FORWARD => "Asked to go forward in the tab.",
        DUPLICATE => "Asked to open a copy of the tab's page next to it.",
        MUTE if on == Some(false) => "Asked to unmute the tab.",
        MUTE => "Asked to mute the tab.",
        SLEEP => "Asked to put the tab to sleep.",
        ESSENTIAL if on == Some(false) => "Asked to take the tab out of Essentials.",
        ESSENTIAL => "Asked to keep the tab in Essentials.",
        SPLIT => "Asked to show the tab side by side with the tab in front.",
        _ => "Asked to take the tab out of the split view.",
    }
}

/// One call checked against the listed tabs, with what the card shows for it.
struct Checked {
    preview: ToolPreview,
    row: TabInfo,
    on: Option<bool>,
}

/// Validates the call against `rows` and describes it. Pure: no shell, no
/// window state.
fn check(tool: &str, args: &Value, rows: &[TabInfo]) -> Result<Checked, ToolRefusal> {
    if !NAMES.contains(&tool) {
        return Err(ToolRefusal::Invalid);
    }
    let (tab, on) = parse_call(tool, args)?;
    let row = resolve(rows, &tab)?;
    Ok(Checked {
        preview: ToolPreview {
            label: label(tool, on).to_owned(),
            rows: tab_rows(row),
            body: None,
            items: 1,
        },
        row: row.clone(),
        on,
    })
}

/// Whether a call cannot reach a tab of another Space: every action but split acts
/// on the Space in front only.
fn out_of_reach(tool: &str, row: &TabInfo, from_space: &str) -> bool {
    tool != SPLIT && row.space != from_space
}

/// One shell step toward one action on a tab.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Step {
    Switch(SpaceId),
    Reload(ItemId),
    Back(ItemId),
    Forward(ItemId),
    Duplicate(ItemId),
    Mute(ItemId, bool),
    Sleep(ItemId),
    Essential(ItemId, bool),
    Split(ItemId),
    LeaveSplit(ItemId),
}

/// The steps of one call. Split first shows a tab of another Space in its Space,
/// as the tab strip does, unless the person is in that Space already.
fn plan(
    tool: &str,
    tab: ItemId,
    tab_space: &str,
    from_space: &str,
    on: Option<bool>,
) -> Option<Vec<Step>> {
    let steps = match tool {
        RELOAD => vec![Step::Reload(tab)],
        BACK => vec![Step::Back(tab)],
        FORWARD => vec![Step::Forward(tab)],
        DUPLICATE => vec![Step::Duplicate(tab)],
        MUTE => vec![Step::Mute(tab, on?)],
        SLEEP => vec![Step::Sleep(tab)],
        ESSENTIAL => vec![Step::Essential(tab, on?)],
        SPLIT => {
            let target = SpaceId::parse(tab_space)?;
            let mut steps = Vec::new();
            if SpaceId::parse(from_space) != Some(target) {
                steps.push(Step::Switch(target));
            }
            steps.push(Step::Split(tab));
            steps
        }
        UNSPLIT => vec![Step::LeaveSplit(tab)],
        _ => return None,
    };
    Some(steps)
}

fn command_of(step: Step) -> zephium_app::Command {
    use zephium_app::{Command, SpaceCommand, TabAction};
    match step {
        Step::Switch(space) => Command::Space(Box::new(SpaceCommand::Switch(space))),
        Step::Reload(id) => Command::Reload(id),
        Step::Back(id) => Command::GoBack(id),
        Step::Forward(id) => Command::GoForward(id),
        Step::Duplicate(id) => Command::TabAction {
            id,
            action: TabAction::Duplicate,
        },
        Step::Mute(id, muted) => Command::SetTabMuted { id, muted },
        Step::Sleep(id) => Command::TabAction {
            id,
            action: TabAction::Sleep,
        },
        Step::Essential(id, essential) => Command::SetTabEssential {
            id,
            essential,
            before: None,
        },
        // The menu's split is the row axis.
        Step::Split(other) => Command::SplitWith {
            other,
            axis: Axis::Row,
        },
        Step::LeaveSplit(id) => Command::LeaveSplit(id),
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
    let tab_and_on = json!({
        "tab": tab["tab"].clone(),
        "on": {
            "type": "boolean",
            "description": "true turns it on, false turns it off."
        }
    });
    vec![
        spec(
            RELOAD,
            "Reload one tab. Use a tab id from list_all_tabs.",
            tab.clone(),
            &["tab"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            BACK,
            "Go back one page in one tab. Use a tab id from list_all_tabs.",
            tab.clone(),
            &["tab"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            FORWARD,
            "Go forward one page in one tab. Use a tab id from list_all_tabs.",
            tab.clone(),
            &["tab"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            DUPLICATE,
            "Open a copy of one tab's page next to it. Use a tab id from list_all_tabs.",
            tab.clone(),
            &["tab"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            MUTE,
            "Mute or unmute one tab. Use a tab id from list_all_tabs.",
            tab_and_on.clone(),
            &["tab", "on"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            SLEEP,
            "Put one tab to sleep now. Use a tab id from list_all_tabs.",
            tab.clone(),
            &["tab"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            ESSENTIAL,
            "Keep one tab in Essentials, or take it out with on false. Use a tab id from list_all_tabs.",
            tab_and_on,
            &["tab", "on"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            SPLIT,
            "Show one tab side by side with the tab in front. Use a tab id from list_all_tabs.",
            tab.clone(),
            &["tab"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            UNSPLIT,
            "Take one tab out of the split view. Use a tab id from list_all_tabs.",
            tab,
            &["tab"],
            Source::Browser,
            Risk::Change,
        ),
    ]
}

impl AppTools for TabsTools {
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
            let checked = check(&request.name, &request.args, &rows)?;
            let mut preview = checked.preview;
            if out_of_reach(&request.name, &checked.row, &request.space) {
                // Nothing runs, so the call changes nothing and is not counted.
                preview.items = 0;
            }
            Ok(preview)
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
            let checked = check(&request.name, &request.args, &rows)?;
            let row = checked.row;
            if out_of_reach(&request.name, &row, &request.space) {
                return Ok(ToolOutput {
                    content: OTHER_SPACE.to_owned(),
                    undo: None,
                });
            }
            let tab = ItemId::parse(&row.id).ok_or(ToolRefusal::Invalid)?;
            let steps = plan(&request.name, tab, &row.space, &request.space, checked.on)
                .ok_or(ToolRefusal::Invalid)?;
            let handle = self.app.state::<zephium_app::Handle>();
            for step in steps {
                if !crate::dispatch_operation(&self.app, &handle, command_of(step)).accepted {
                    return Err(ToolRefusal::Unavailable);
                }
            }
            Ok(ToolOutput {
                content: answer(&request.name, checked.on).to_owned(),
                // None of these has an entry in the undo log yet.
                undo: None,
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

    fn row(id: &ItemId, space: &SpaceId) -> TabInfo {
        TabInfo {
            id: id.to_string(),
            space: space.to_string(),
            host: "a.example".to_owned(),
            title: "A".to_owned(),
        }
    }

    /// A good call of `tool` on `id`: `on` is added for mute and Essentials.
    fn call(tool: &str, id: &ItemId) -> Value {
        if takes_on(tool) {
            json!({ "tab": id.to_string(), "on": true })
        } else {
            json!({ "tab": id.to_string() })
        }
    }

    #[test]
    fn the_arguments_are_checked_before_anything_else() {
        let id = tab_id();
        assert_eq!(
            parse_call(RELOAD, &json!({ "tab": id.to_string() })),
            Ok((id, None))
        );
        for (bad, refusal) in [
            (json!({}), ToolRefusal::Argument("tab")),
            (json!({ "tab": "" }), ToolRefusal::Argument("tab")),
            (
                json!({ "tab": "not-a-tab-id" }),
                ToolRefusal::Argument("tab"),
            ),
            (json!({ "tab": 5 }), ToolRefusal::Argument("tab")),
            (
                json!({ "tab": id.to_string(), "on": true }),
                ToolRefusal::Invalid,
            ),
            (
                json!({ "tab": id.to_string(), "extra": 1 }),
                ToolRefusal::Invalid,
            ),
            (json!([id.to_string()]), ToolRefusal::Invalid),
            (Value::Null, ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_call(RELOAD, &bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn mute_and_essentials_take_on_as_a_boolean() {
        let id = tab_id();
        assert_eq!(
            parse_call(MUTE, &json!({ "tab": id.to_string(), "on": false })),
            Ok((id, Some(false)))
        );
        for bad in [
            json!({ "tab": id.to_string() }),
            json!({ "tab": id.to_string(), "on": "yes" }),
            json!({ "tab": id.to_string(), "on": 1 }),
        ] {
            assert_eq!(
                parse_call(ESSENTIAL, &bad),
                Err(ToolRefusal::Argument("on")),
                "{bad}"
            );
        }
    }

    #[test]
    fn an_unlisted_tab_is_not_found_for_any_action() {
        let space = SpaceId::generate();
        let listed = tab_id();
        let rows = [row(&listed, &space)];
        let stranger = tab_id();
        for tool in NAMES {
            assert!(check(tool, &call(tool, &listed), &rows).is_ok(), "{tool}");
            assert!(
                matches!(
                    check(tool, &call(tool, &stranger), &rows),
                    Err(ToolRefusal::NotFound)
                ),
                "{tool}"
            );
            assert!(
                matches!(
                    check(tool, &call(tool, &listed), &[]),
                    Err(ToolRefusal::NotFound)
                ),
                "{tool}"
            );
        }
        assert!(matches!(
            check("tab_close_all", &call(RELOAD, &listed), &rows),
            Err(ToolRefusal::Invalid)
        ));
    }

    #[test]
    fn every_action_is_a_change_of_one_thing_that_shows_host_title_and_space() {
        let space = SpaceId::generate();
        let id = tab_id();
        let rows = [row(&id, &space)];
        for tool in NAMES {
            let checked = check(tool, &call(tool, &id), &rows).unwrap();
            assert_eq!(checked.preview.items, 1, "{tool}");
            assert_eq!(checked.preview.body, None, "{tool}");
            assert_eq!(
                checked.preview.rows,
                [
                    ("Tab".to_owned(), "a.example - A".to_owned()),
                    ("Space".to_owned(), space.to_string()),
                ],
                "{tool}"
            );
        }
        for spec in tool_specs() {
            assert_eq!(spec.risk, Risk::Change, "{}", spec.def.name);
        }
    }

    #[test]
    fn a_tab_of_another_space_is_out_of_reach_for_every_action_but_split() {
        let (here, there) = (SpaceId::generate(), SpaceId::generate());
        let other = row(&tab_id(), &there);
        for tool in NAMES {
            assert_eq!(
                out_of_reach(tool, &other, &here.to_string()),
                *tool != SPLIT,
                "{tool}"
            );
            assert!(!out_of_reach(tool, &other, &there.to_string()), "{tool}");
        }
    }

    #[test]
    fn each_action_is_one_shell_step_and_split_shows_its_space_first() {
        let tab = tab_id();
        let (here, there) = (SpaceId::generate(), SpaceId::generate());
        let (home, away) = (here.to_string(), there.to_string());
        assert_eq!(
            plan(RELOAD, tab, &away, &home, None),
            Some(vec![Step::Reload(tab)])
        );
        assert_eq!(
            plan(BACK, tab, &away, &home, None),
            Some(vec![Step::Back(tab)])
        );
        assert_eq!(
            plan(FORWARD, tab, &away, &home, None),
            Some(vec![Step::Forward(tab)])
        );
        assert_eq!(
            plan(DUPLICATE, tab, &away, &home, None),
            Some(vec![Step::Duplicate(tab)])
        );
        assert_eq!(
            plan(SLEEP, tab, &away, &home, None),
            Some(vec![Step::Sleep(tab)])
        );
        assert_eq!(
            plan(UNSPLIT, tab, &away, &home, None),
            Some(vec![Step::LeaveSplit(tab)])
        );
        assert_eq!(
            plan(MUTE, tab, &away, &home, Some(false)),
            Some(vec![Step::Mute(tab, false)])
        );
        assert_eq!(
            plan(ESSENTIAL, tab, &away, &home, Some(true)),
            Some(vec![Step::Essential(tab, true)])
        );
        assert_eq!(plan(MUTE, tab, &away, &home, None), None);
        assert_eq!(
            plan(SPLIT, tab, &away, &home, None),
            Some(vec![Step::Switch(there), Step::Split(tab)])
        );
        assert_eq!(
            plan(SPLIT, tab, &home, &home, None),
            Some(vec![Step::Split(tab)])
        );
        assert_eq!(plan(SPLIT, tab, "bad space", &home, None), None);
    }

    #[test]
    fn each_step_is_the_command_the_tab_menu_sends() {
        use zephium_app::{Command, SpaceCommand, TabAction};
        let tab = tab_id();
        let space = SpaceId::generate();
        assert!(matches!(
            command_of(Step::Switch(space)),
            Command::Space(command) if *command == SpaceCommand::Switch(space)
        ));
        assert!(matches!(
            command_of(Step::Reload(tab)),
            Command::Reload(id) if id == tab
        ));
        assert!(matches!(
            command_of(Step::Back(tab)),
            Command::GoBack(id) if id == tab
        ));
        assert!(matches!(
            command_of(Step::Forward(tab)),
            Command::GoForward(id) if id == tab
        ));
        assert!(matches!(
            command_of(Step::Duplicate(tab)),
            Command::TabAction { id, action: TabAction::Duplicate } if id == tab
        ));
        assert!(matches!(
            command_of(Step::Sleep(tab)),
            Command::TabAction { id, action: TabAction::Sleep } if id == tab
        ));
        assert!(matches!(
            command_of(Step::Mute(tab, true)),
            Command::SetTabMuted { id, muted: true } if id == tab
        ));
        assert!(matches!(
            command_of(Step::Essential(tab, false)),
            Command::SetTabEssential { id, essential: false, before: None } if id == tab
        ));
        assert!(matches!(
            command_of(Step::Split(tab)),
            Command::SplitWith { other, axis: Axis::Row } if other == tab
        ));
        assert!(matches!(
            command_of(Step::LeaveSplit(tab)),
            Command::LeaveSplit(id) if id == tab
        ));
    }

    #[test]
    fn the_rows_name_these_tools_in_the_change_group() {
        assert_eq!(ROWS.len(), NAMES.len());
        for row in ROWS {
            assert_eq!(row.group, "tabs_change");
            assert!(row.outside, "{}", row.inner);
            assert!(NAMES.contains(&row.inner), "{}", row.inner);
        }
    }

    #[test]
    fn specs_are_closed_and_classed_as_the_design_says() {
        let specs = tool_specs();
        let seen: Vec<_> = specs
            .iter()
            .map(|tool| (tool.def.name.as_str(), tool.source, tool.risk))
            .collect();
        let expected: Vec<_> = NAMES
            .iter()
            .map(|name| (*name, Source::Browser, Risk::Change))
            .collect();
        assert_eq!(seen, expected);
        for tool in &specs {
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
            let required = if takes_on(&tool.def.name) {
                json!(["tab", "on"])
            } else {
                json!(["tab"])
            };
            assert_eq!(tool.def.schema["required"], required, "{}", tool.def.name);
        }
    }
}
