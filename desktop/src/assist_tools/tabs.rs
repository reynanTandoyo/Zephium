//! Actions on one tab for Ask Zephium and outside AI apps (`docs/fork-ai-tools.md`):
//! reload, back, forward, duplicate, mute, sleep, Essentials and split view, one tool
//! each, so the log names the action. A tab is named by the id `list_all_tabs` prints
//! (`browser.rs`). The shell acts on the focused Space only: split first shows a tab
//! of another Space in its Space; every other action is answered with the step to
//! take first (`focus_tab`). The shell still decides, so an answer says what was asked.
//!
//! Tab groups (T-1374): create, rename, end, move tabs into or out of a group, and
//! close a group with its tabs. A group is named by the id `list_all_tabs` prints.
//! Every group call reads the tabs and groups again in its run, and one that names a
//! tab or group of another Space is answered with the step to take first.
//!
//! Closed tabs (T-1376): `tabs_closed` lists what can be reopened and `tab_reopen`
//! brings one back. Both ask the shell what the history page asks it. A line has the
//! title and host of a tab, never its address.

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use tauri::Manager as _;
use zephium_core::ids::{ItemId, ProfileId, SpaceId};
use zephium_core::split::Axis;
use zephium_ipc::{ClosedTabView, HistoryCall, HistoryResponse};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    bool_arg, only_keys, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview,
    ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::{PlacedTab, TabLayout, UndoAction};

use super::common::{join_bounded, no_arguments, one_line, private_now, spec};
use crate::page_assist::{all_groups, all_tabs, is_today_tab, GroupInfo, TabInfo};

const RELOAD: &str = "tab_reload";
const BACK: &str = "tab_back";
const FORWARD: &str = "tab_forward";
const DUPLICATE: &str = "tab_duplicate";
const MUTE: &str = "tab_mute";
const SLEEP: &str = "tab_sleep";
const ESSENTIAL: &str = "tab_essential";
const SPLIT: &str = "tab_split";
const UNSPLIT: &str = "tab_unsplit";
const GROUP_CREATE: &str = "tab_group_create";
const GROUP_RENAME: &str = "tab_group_rename";
const GROUP_END: &str = "tab_group_end";
const GROUP_MOVE: &str = "tab_group_move";
const GROUP_CLOSE: &str = "tab_group_close";
const CLOSED: &str = "tabs_closed";
const REOPEN: &str = "tab_reopen";
/// The closed-tab tools of this file.
const CLOSED_NAMES: &[&str] = &[CLOSED, REOPEN];
/// Most closed tabs `tabs_closed` lists, and how many it lists unasked.
const MAX_CLOSED: u64 = 30;
/// Longest closed-tab id `tab_reopen` accepts, in bytes.
const MAX_CLOSED_ID: usize = 64;
/// The single-tab tools of this file.
const TAB_NAMES: &[&str] = &[
    RELOAD, BACK, FORWARD, DUPLICATE, MUTE, SLEEP, ESSENTIAL, SPLIT, UNSPLIT,
];
/// The group tools of this file.
const GROUP_NAMES: &[&str] = &[
    GROUP_CREATE,
    GROUP_RENAME,
    GROUP_END,
    GROUP_MOVE,
    GROUP_CLOSE,
];
/// Every tool of this file: the single-tab tools, then the group tools. The tests
/// check the whole list; `check` only needs the two lists above.
#[cfg(test)]
const NAMES: &[&str] = &[
    RELOAD,
    BACK,
    FORWARD,
    DUPLICATE,
    MUTE,
    SLEEP,
    ESSENTIAL,
    SPLIT,
    UNSPLIT,
    GROUP_CREATE,
    GROUP_RENAME,
    GROUP_END,
    GROUP_MOVE,
    GROUP_CLOSE,
    CLOSED,
    REOPEN,
];
/// Longest tab id the tools accept, in bytes (as `browser.rs`).
const MAX_TAB_ID: usize = 64;
/// Longest title in a preview row, in characters (as `browser.rs`).
const TITLE_CHARS: usize = 80;
/// Most tabs one group call names (as `spaces.rs` names for a move).
const MAX_GROUP_TABS: usize = 50;
/// Longest name a group call takes, in characters.
const NAME_ARG_CHARS: usize = 60;
/// Longest group name a preview shows, in characters: the shell keeps 64.
const SHOWN_NAME_CHARS: usize = 64;
/// The answer for a tab of another Space: the shell acts on the Space in front only.
const OTHER_SPACE: &str =
    "That tab is in another Space. Use focus_tab with its tab id first, then call this tool again.";
/// The answer for a group call that names a tab or group of another Space.
const OTHER_SPACE_GROUP: &str = "Some of these are in another Space. Use focus_tab with one of their tab ids first, then call this tool again.";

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
    Row {
        group: "tabs_change",
        action: "group",
        inner: GROUP_CREATE,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "rename_group",
        inner: GROUP_RENAME,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "end_group",
        inner: GROUP_END,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "move_to_group",
        inner: GROUP_MOVE,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "close_group",
        inner: GROUP_CLOSE,
        outside: true,
    },
    Row {
        group: "tabs_find",
        action: "closed",
        inner: CLOSED,
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "reopen",
        inner: REOPEN,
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
    if !TAB_NAMES.contains(&tool) {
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

/// The arguments of one group call, read closed: nothing else may be present.
#[derive(Clone, Debug, PartialEq, Eq)]
enum GroupCall {
    Create {
        tabs: Vec<ItemId>,
        name: String,
    },
    Rename {
        group: ItemId,
        name: String,
    },
    End {
        group: ItemId,
    },
    Close {
        group: ItemId,
    },
    /// Into `group`, or out of its group when `group` is `None`.
    Move {
        tabs: Vec<ItemId>,
        group: Option<ItemId>,
    },
}

/// The `tabs` argument: 1 to 50 tab ids of this app, a repeated one counted once.
fn tabs_arg(args: &Value) -> Result<Vec<ItemId>, ToolRefusal> {
    let refused = ToolRefusal::Argument("tabs");
    let list = args.get("tabs").and_then(Value::as_array).ok_or(refused)?;
    if !(1..=MAX_GROUP_TABS).contains(&list.len()) {
        return Err(refused);
    }
    let mut tabs: Vec<ItemId> = Vec::with_capacity(list.len());
    for value in list {
        let id = value
            .as_str()
            .filter(|text| text.len() <= MAX_TAB_ID)
            .and_then(ItemId::parse)
            .ok_or(refused)?;
        if !tabs.contains(&id) {
            tabs.push(id);
        }
    }
    Ok(tabs)
}

/// The `name` argument of a group call: 1 to 60 characters.
fn group_name_arg(args: &Value) -> Result<String, ToolRefusal> {
    str_arg(args, "name", NAME_ARG_CHARS).ok_or(ToolRefusal::Argument("name"))
}

/// The `group` argument: a group id as `list_all_tabs` printed it. Whether it is
/// listed is [`group_by`]'s question.
fn group_arg(args: &Value) -> Result<ItemId, ToolRefusal> {
    str_arg(args, "group", MAX_TAB_ID)
        .and_then(|text| ItemId::parse(&text))
        .ok_or(ToolRefusal::Argument("group"))
}

/// The `group` argument of a move: a group id, or `null` for out of its group.
fn target_arg(args: &Value) -> Result<Option<ItemId>, ToolRefusal> {
    match args.get("group") {
        Some(Value::Null) => Ok(None),
        Some(_) => group_arg(args).map(Some),
        None => Err(ToolRefusal::Argument("group")),
    }
}

/// One group call with its arguments read, or the refusal for the first bad one.
fn parse_group(tool: &str, args: &Value) -> Result<GroupCall, ToolRefusal> {
    let keys: &[&str] = match tool {
        GROUP_CREATE => &["tabs", "name"],
        GROUP_RENAME => &["group", "name"],
        GROUP_END | GROUP_CLOSE => &["group"],
        GROUP_MOVE => &["tabs", "group"],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, keys) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(match tool {
        GROUP_CREATE => GroupCall::Create {
            tabs: tabs_arg(args)?,
            name: group_name_arg(args)?,
        },
        GROUP_RENAME => GroupCall::Rename {
            group: group_arg(args)?,
            name: group_name_arg(args)?,
        },
        GROUP_END => GroupCall::End {
            group: group_arg(args)?,
        },
        GROUP_CLOSE => GroupCall::Close {
            group: group_arg(args)?,
        },
        _ => GroupCall::Move {
            tabs: tabs_arg(args)?,
            group: target_arg(args)?,
        },
    })
}

/// The listed group with this id, or `NotFound`.
fn group_by<'a>(groups: &'a [GroupInfo], id: &ItemId) -> Result<&'a GroupInfo, ToolRefusal> {
    let wanted = id.to_string();
    groups
        .iter()
        .find(|group| group.id == wanted)
        .ok_or(ToolRefusal::NotFound)
}

/// Whether one of `tabs` is in another Space than `space`. A tab that is not
/// listed is `NotFound`.
fn tabs_away(rows: &[TabInfo], tabs: &[ItemId], space: &str) -> Result<bool, ToolRefusal> {
    let mut away = false;
    for tab in tabs {
        away |= resolve(rows, tab)?.space != space;
    }
    Ok(away)
}

/// A count for a preview's `items`, never more than `u32::MAX`.
fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The card rows of a group: its name and how many tabs it holds.
fn group_rows(group: &GroupInfo) -> Vec<(String, String)> {
    vec![
        ("Group".to_owned(), one_line(&group.name, SHOWN_NAME_CHARS)),
        ("Tabs".to_owned(), group.tabs.len().to_string()),
    ]
}

/// One group call checked against the listed tabs and groups.
struct GroupChecked {
    preview: ToolPreview,
    call: GroupCall,
    /// A tab or group of the call is in another Space than the one in front.
    away: bool,
}

/// Validates one group call against `rows` and `groups` and describes it. Pure:
/// no shell, no window state. `space` is the Space in front.
fn check_group(
    tool: &str,
    args: &Value,
    space: &str,
    rows: &[TabInfo],
    groups: &[GroupInfo],
) -> Result<GroupChecked, ToolRefusal> {
    let call = parse_group(tool, args)?;
    let (label, card, items, away) = match &call {
        GroupCall::Create { tabs, name } => (
            "Group tabs",
            vec![
                ("Tabs".to_owned(), tabs.len().to_string()),
                ("Name".to_owned(), one_line(name, SHOWN_NAME_CHARS)),
            ],
            tabs.len(),
            tabs_away(rows, tabs, space)?,
        ),
        GroupCall::Rename { group, name } => {
            let found = group_by(groups, group)?;
            (
                "Rename a tab group",
                vec![
                    ("Group".to_owned(), one_line(&found.name, SHOWN_NAME_CHARS)),
                    ("New name".to_owned(), one_line(name, SHOWN_NAME_CHARS)),
                ],
                1,
                found.space != space,
            )
        }
        GroupCall::End { group } => {
            let found = group_by(groups, group)?;
            (
                "End a tab group",
                group_rows(found),
                found.tabs.len(),
                found.space != space,
            )
        }
        GroupCall::Close { group } => {
            let found = group_by(groups, group)?;
            (
                "Close a tab group and its tabs",
                group_rows(found),
                found.tabs.len(),
                found.space != space,
            )
        }
        GroupCall::Move { tabs, group } => {
            let mut away = tabs_away(rows, tabs, space)?;
            let target = match group {
                Some(group) => {
                    let found = group_by(groups, group)?;
                    away |= found.space != space;
                    one_line(&found.name, SHOWN_NAME_CHARS)
                }
                None => "None".to_owned(),
            };
            let label = if group.is_some() {
                "Move tabs to a group"
            } else {
                "Take tabs out of their group"
            };
            (
                label,
                vec![
                    ("Tabs".to_owned(), tabs.len().to_string()),
                    ("Group".to_owned(), target),
                ],
                tabs.len(),
                away,
            )
        }
    };
    Ok(GroupChecked {
        preview: ToolPreview {
            label: label.to_owned(),
            rows: card,
            body: None,
            items: count(items),
        },
        call,
        away,
    })
}

/// The shell commands of one group call, in order: a move is one `MoveTab` per tab.
fn group_commands(call: GroupCall) -> Vec<zephium_app::Command> {
    use zephium_app::{Command, GroupCommand, SpaceCommand};
    let send = |command: GroupCommand| Command::Space(Box::new(SpaceCommand::Group(command)));
    match call {
        GroupCall::Create { tabs, name } => vec![send(GroupCommand::Create { tabs, name })],
        GroupCall::Rename { group, name } => vec![send(GroupCommand::Rename { group, name })],
        GroupCall::End { group } => vec![send(GroupCommand::Ungroup(group))],
        GroupCall::Close { group } => vec![send(GroupCommand::Close(group))],
        GroupCall::Move { tabs, group } => tabs
            .into_iter()
            .map(|tab| {
                send(GroupCommand::MoveTab {
                    tab,
                    group,
                    before: None,
                })
            })
            .collect(),
    }
}

/// What the answer says the group call asked for. The service confirms nothing more.
fn group_answer(tool: &str) -> &'static str {
    match tool {
        GROUP_CREATE => "Asked to group the tabs.",
        GROUP_RENAME => "Asked to rename the tab group.",
        GROUP_END => "Asked to end the tab group. Its tabs stay open.",
        GROUP_MOVE => "Asked to move the tabs.",
        _ => "Asked to close the tab group and its tabs.",
    }
}

/// The preview of one group call. A call that names another Space counts nothing.
fn group_preview(request: &ToolRequest) -> Result<ToolPreview, ToolRefusal> {
    let rows = all_tabs(&request.profile);
    let groups = all_groups(&request.profile);
    let checked = check_group(&request.name, &request.args, &request.space, &rows, &groups)?;
    let mut preview = checked.preview;
    if checked.away {
        // Nothing runs, so the call changes nothing and is not counted.
        preview.items = 0;
    }
    Ok(preview)
}

/// Runs one group call after checking it again: one shell command per step.
async fn group_run(
    app: &tauri::AppHandle,
    request: &ToolRequest,
) -> Result<ToolOutput, ToolRefusal> {
    // Looked up again now: a group or tab changed since the preview is NotFound.
    let rows = all_tabs(&request.profile);
    let groups = all_groups(&request.profile);
    let checked = check_group(&request.name, &request.args, &request.space, &rows, &groups)?;
    if checked.away {
        return Ok(ToolOutput {
            content: OTHER_SPACE_GROUP.to_owned(),
            undo: None,
        });
    }
    // The tabs the call changes, remembered as they stand now.
    let members = |id: &ItemId| group_by(&groups, id).map(|group| group.tabs.clone());
    let named: Vec<String> = match &checked.call {
        GroupCall::Create { tabs, .. } | GroupCall::Move { tabs, .. } => {
            tabs.iter().map(ToString::to_string).collect()
        }
        GroupCall::Rename { group, .. } | GroupCall::End { group } | GroupCall::Close { group } => {
            members(group)?
        }
    };
    let closes = matches!(checked.call, GroupCall::Close { .. });
    let layout = layout_of(&rows, &groups, &named, is_today_tab);
    let closed_before = if closes {
        closed_ids(app, request.profile).await
    } else {
        None
    };
    let handle = app.state::<zephium_app::Handle>();
    for command in group_commands(checked.call) {
        if !crate::dispatch_operation(app, &handle, command).accepted {
            return Err(ToolRefusal::Unavailable);
        }
    }
    let undo = if closes {
        with_closed(app, request.profile, layout, &rows, closed_before).await
    } else {
        Some(layout)
    };
    Ok(ToolOutput {
        content: group_answer(&request.name).to_owned(),
        undo: undo.map(UndoAction::Tabs),
    })
}

/// Where the tabs `named` stand in `rows` and `groups`.
fn layout_of(
    rows: &[TabInfo],
    groups: &[GroupInfo],
    named: &[String],
    today: impl Fn(&str, &str) -> bool,
) -> TabLayout {
    let group_of = |tab: &str| {
        groups
            .iter()
            .find(|group| group.tabs.iter().any(|member| member == tab))
    };
    let mut layout = TabLayout::default();
    for (at, row) in rows.iter().enumerate() {
        if !named.contains(&row.id) {
            continue;
        }
        let group = group_of(&row.id);
        if let Some(group) = group {
            if !layout.groups.iter().any(|(id, _)| *id == group.id) {
                layout.groups.push((group.id.clone(), group.name.clone()));
            }
        }
        layout.tabs.push(PlacedTab {
            tab: row.id.clone(),
            space: row.space.clone(),
            group: group.map(|group| group.id.clone()),
            behind: rows
                .get(at + 1)
                .filter(|next| next.space == row.space)
                .map(|next| (next.id.clone(), group_of(&next.id).map(|g| g.id.clone()))),
            today: today(&row.space, &row.id),
            closed: None,
        });
    }
    layout
}

/// The layout of the tabs `named` of `profile` as they stand now.
pub(super) fn remember(profile: &ProfileId, named: &[String]) -> TabLayout {
    let rows = all_tabs(profile);
    layout_of(&rows, &all_groups(profile), named, is_today_tab)
}

/// The closed-tab ids of the profile, or `None` when they cannot be read.
pub(super) async fn closed_ids(
    app: &tauri::AppHandle,
    profile: ProfileId,
) -> Option<HashSet<String>> {
    let tabs = closed_tabs(app, profile).await.ok()?;
    Some(tabs.into_iter().map(|tab| tab.id).collect())
}

/// Adds to `layout` the closed-tab ids a close made since `before`. `None`
/// (no Undo) when they cannot be read.
pub(super) async fn with_closed(
    app: &tauri::AppHandle,
    profile: ProfileId,
    mut layout: TabLayout,
    rows: &[TabInfo],
    before: Option<HashSet<String>>,
) -> Option<TabLayout> {
    let before = before?;
    let mut new = closed_tabs(app, profile).await.ok()?;
    new.retain(|tab| !before.contains(&tab.id));
    for placed in &mut layout.tabs {
        let Some(row) = rows.iter().find(|row| row.id == placed.tab) else {
            continue;
        };
        // Oldest first: tabs are closed in the order they are listed.
        let found = new.iter().rposition(|tab| {
            tab.title == row.title
                && zephium_app::work_sites::host_of(&tab.url).unwrap_or_default() == row.host
        });
        placed.closed = found.map(|at| new.remove(at).id);
    }
    Some(layout)
}

/// One step that puts tabs back.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Put {
    /// At the top level before `before`, or at the end.
    Root {
        tab: String,
        before: Option<String>,
    },
    Into {
        tab: String,
        group: String,
        before: Option<String>,
    },
    Create {
        tabs: Vec<String>,
        name: String,
    },
    Rename {
        group: String,
        name: String,
    },
}

/// The steps for the open tabs of one Space. `tabs` are in their old order and
/// `present` are the tabs open now; `standing` are the groups that still exist.
/// Tabs are placed from the last to the first, so the tab behind is in place.
fn put_back(
    tabs: &[PlacedTab],
    groups: &[(String, String)],
    present: &HashSet<String>,
    standing: &HashMap<String, String>,
) -> Vec<Put> {
    let stands = |group: &Option<String>| {
        group
            .as_ref()
            .filter(|group| standing.contains_key(*group))
            .cloned()
    };
    let behind = |placed: &PlacedTab| {
        placed
            .behind
            .as_ref()
            .filter(|(tab, _)| present.contains(tab))
            .cloned()
    };
    let mut steps = Vec::new();
    let ordered = || tabs.iter().rev().filter(|placed| placed.today);
    for placed in ordered().filter(|placed| stands(&placed.group).is_none()) {
        steps.push(Put::Root {
            tab: placed.tab.clone(),
            before: behind(placed).map(|(tab, group)| stands(&group).unwrap_or(tab)),
        });
    }
    for placed in ordered() {
        if let Some(group) = stands(&placed.group) {
            steps.push(Put::Into {
                tab: placed.tab.clone(),
                before: behind(placed)
                    .filter(|(_, other)| other.as_ref() == Some(&group))
                    .map(|(tab, _)| tab),
                group,
            });
        }
    }
    for (group, name) in groups {
        let members: Vec<String> = tabs
            .iter()
            .filter(|placed| placed.today && placed.group.as_ref() == Some(group))
            .map(|placed| placed.tab.clone())
            .collect();
        match standing.get(group) {
            _ if members.is_empty() => {}
            Some(now) if now != name => steps.push(Put::Rename {
                group: group.clone(),
                name: name.clone(),
            }),
            Some(_) => {}
            None => steps.push(Put::Create {
                tabs: members,
                name: name.clone(),
            }),
        }
    }
    steps
}

fn put_command(put: Put) -> Option<zephium_app::Command> {
    use zephium_app::{Command, GroupCommand, SpaceCommand};
    let id = |text: &str| ItemId::parse(text);
    let group = |command| Command::Space(Box::new(SpaceCommand::Group(command)));
    Some(match put {
        // The sidebar's own drop: it also takes a tab out of its group.
        Put::Root { tab, before } => Command::SetTabEssential {
            id: id(&tab)?,
            essential: false,
            before: before.as_deref().and_then(id),
        },
        Put::Into {
            tab,
            group: into,
            before,
        } => group(GroupCommand::MoveTab {
            tab: id(&tab)?,
            group: Some(id(&into)?),
            before: before.as_deref().and_then(id),
        }),
        Put::Create { tabs, name } => group(GroupCommand::Create {
            tabs: tabs.iter().filter_map(|tab| id(tab)).collect(),
            name,
        }),
        Put::Rename { group: of, name } => group(GroupCommand::Rename {
            group: id(&of)?,
            name,
        }),
    })
}

fn open_ids(profile: &ProfileId) -> HashSet<String> {
    all_tabs(profile).into_iter().map(|tab| tab.id).collect()
}

/// Reopens one closed tab and waits until it is listed; its new id.
async fn reopen(app: &tauri::AppHandle, profile: ProfileId, closed: String) -> Option<String> {
    let before = open_ids(&profile);
    let call = HistoryCall::ReopenClosed { id: closed };
    if !matches!(
        history_send(app, profile, call).await,
        Ok(HistoryResponse::Reopened)
    ) {
        return None;
    }
    for _ in 0..40 {
        if let Some(id) = open_ids(&profile).difference(&before).next() {
            return Some(id.clone());
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    None
}

/// The one Undo of grouped, moved and closed tabs, for Ask Zephium and outside
/// apps: each tab goes back to its Space, group and place, a closed one is
/// reopened. Returns how many tabs are gone and were left out, or `None` when
/// the shell refused a step or nothing could be put back.
pub(crate) async fn restore_tabs(
    app: &tauri::AppHandle,
    profile: ProfileId,
    layout: &TabLayout,
) -> Option<usize> {
    use zephium_app::{Command, SpaceCommand};
    let handle = app.state::<zephium_app::Handle>();
    let send = |command| crate::dispatch_operation(app, &handle, command).accepted;
    let switch = |space| Command::Space(Box::new(SpaceCommand::Switch(space)));
    let mut tabs = layout.tabs.clone();
    let mut renamed: HashMap<String, String> = HashMap::new();
    let mut gone = HashSet::new();
    // Last closed first, so each returns to the position it was closed at.
    for placed in tabs.iter_mut().rev() {
        if open_ids(&profile).contains(&placed.tab) {
            continue;
        }
        let new = match placed.closed.clone() {
            Some(closed) => reopen(app, profile, closed).await,
            None => None,
        };
        match new {
            Some(new) => {
                renamed.insert(placed.tab.clone(), new.clone());
                placed.tab = new;
            }
            None => {
                gone.insert(placed.tab.clone());
            }
        }
    }
    let left_out = gone.len();
    tabs.retain(|placed| !gone.contains(&placed.tab));
    if tabs.is_empty() {
        return None;
    }
    for placed in &mut tabs {
        if let Some((tab, _)) = &mut placed.behind {
            if let Some(new) = renamed.get(tab) {
                *tab = new.clone();
            }
        }
    }
    let mut ok = true;
    let mut spaces: Vec<String> = Vec::new();
    for placed in &tabs {
        if !spaces.contains(&placed.space) {
            spaces.push(placed.space.clone());
        }
    }
    for space in spaces {
        let target = SpaceId::parse(&space)?;
        let here: Vec<PlacedTab> = tabs
            .iter()
            .filter(|placed| placed.space == space)
            .cloned()
            .collect();
        // A tab moved to another Space is moved back from there.
        let rows = all_tabs(&profile);
        for placed in &here {
            let Some(row) = rows.iter().find(|row| row.id == placed.tab) else {
                continue;
            };
            if row.space != space {
                let from = SpaceId::parse(&row.space)?;
                let tab = ItemId::parse(&placed.tab)?;
                ok &= send(switch(from));
                ok &= send(Command::Space(Box::new(SpaceCommand::MoveTab {
                    tab,
                    space: target,
                })));
            }
        }
        ok &= send(switch(target));
        let standing: HashMap<String, String> = all_groups(&profile)
            .into_iter()
            .filter(|group| group.space == space)
            .map(|group| (group.id, group.name))
            .collect();
        for put in put_back(&here, &layout.groups, &open_ids(&profile), &standing) {
            ok &= put_command(put).is_some_and(send);
        }
    }
    // Counts only: never an id or a title.
    crate::write_diagnostic(format_args!("tabs undo: ok={ok} left_out={left_out}"));
    ok.then_some(left_out)
}

/// The `limit` argument of `tabs_closed`: 1 to 30, 30 when left out.
fn closed_limit(args: &Value) -> Result<usize, ToolRefusal> {
    if !no_arguments(args) && !only_keys(args, &["limit"]) {
        return Err(ToolRefusal::Invalid);
    }
    let limit = match args.get("limit") {
        None | Some(Value::Null) => MAX_CLOSED,
        Some(_) => uint_arg(args, "limit", 1, MAX_CLOSED).ok_or(ToolRefusal::Argument("limit"))?,
    };
    usize::try_from(limit).map_err(|_| ToolRefusal::Argument("limit"))
}

/// The `id` argument of `tab_reopen`; `None` means the tab closed last.
fn reopen_id(args: &Value) -> Result<Option<String>, ToolRefusal> {
    if !no_arguments(args) && !only_keys(args, &["id"]) {
        return Err(ToolRefusal::Invalid);
    }
    if args.get("id").is_none_or(Value::is_null) {
        return Ok(None);
    }
    let id = str_arg(args, "id", MAX_CLOSED_ID).ok_or(ToolRefusal::Argument("id"))?;
    // The shell takes only the spelling it printed.
    if !(HistoryCall::ReopenClosed { id: id.clone() }).validate() {
        return Err(ToolRefusal::Argument("id"));
    }
    Ok(Some(id))
}

/// The closed tab `id` names, or the newest one: `tabs` is newest first.
fn pick<'a>(tabs: &'a [ClosedTabView], id: Option<&str>) -> Result<&'a ClosedTabView, ToolRefusal> {
    tabs.iter()
        .find(|tab| id.is_none_or(|id| tab.id == id))
        .ok_or(ToolRefusal::NotFound)
}

/// The host of a web address, or nothing: the path and query never leave.
fn host_of(url: &str) -> String {
    zephium_app::work_sites::host_of(url)
        .map(|host| one_line(host.trim_start_matches("www."), 100))
        .unwrap_or_default()
}

/// When the tab was closed. The shell makes the id (a ULID) at that moment, so
/// its first 48 bits are the time in milliseconds.
fn closed_at(id: &str) -> String {
    zephium_core::ids::ClosedSessionId::parse(id)
        .and_then(|id| i64::try_from(u128::from_be_bytes(id.bytes()) >> 80).ok())
        .and_then(|ms| zephium_calendar::jiff::Timestamp::from_millisecond(ms).ok())
        .map(|at| at.strftime("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| "unknown".to_owned())
}

/// `<id> | <title> | <host> | <time>`, one line per closed tab, newest first.
fn closed_text(tabs: &[ClosedTabView], limit: usize) -> String {
    let lines: Vec<String> = tabs
        .iter()
        .take(limit)
        .map(|tab| {
            format!(
                "{} | {} | {} | {}",
                one_line(&tab.id, MAX_CLOSED_ID),
                one_line(&tab.title, TITLE_CHARS),
                host_of(&tab.url),
                closed_at(&tab.id),
            )
        })
        .collect();
    if lines.is_empty() {
        return "No closed tabs to reopen.".to_owned();
    }
    join_bounded(&lines)
}

/// The card of `tab_reopen`: the title and host of the tab that comes back.
fn reopen_preview(tab: &ClosedTabView) -> ToolPreview {
    let title = one_line(&tab.title, TITLE_CHARS);
    let host = host_of(&tab.url);
    let shown = match (host.is_empty(), title.is_empty()) {
        (false, false) => format!("{host} - {title}"),
        (false, true) => host,
        (true, false) => title,
        (true, true) => "Untitled".to_owned(),
    };
    ToolPreview {
        label: "Reopen a closed tab".to_owned(),
        rows: vec![("Tab".to_owned(), shown)],
        body: None,
        items: 1,
    }
}

/// Sends one history call to the shell and waits, as the `history_call` command does.
async fn history_send(
    app: &tauri::AppHandle,
    profile: ProfileId,
    call: HistoryCall,
) -> Result<HistoryResponse, ToolRefusal> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let shell = app.state::<zephium_app::Handle>().inner().clone();
    if !shell.dispatch(zephium_app::Command::HistoryCall {
        expected_profile: profile,
        call: Box::new(call),
        done: zephium_app::HistoryCompletion::new(move |response| {
            let _ = send.send(response);
        }),
    }) {
        return Err(ToolRefusal::Unavailable);
    }
    match tokio::time::timeout(std::time::Duration::from_secs(8), receive).await {
        Ok(Ok(response)) => Ok(response),
        _ => Err(ToolRefusal::Unavailable),
    }
}

/// The profile's closed tabs, newest first.
async fn closed_tabs(
    app: &tauri::AppHandle,
    profile: ProfileId,
) -> Result<Vec<ClosedTabView>, ToolRefusal> {
    match history_send(app, profile, HistoryCall::ClosedTabs).await? {
        HistoryResponse::ClosedTabs { tabs } => Ok(tabs),
        _ => Err(ToolRefusal::Unavailable),
    }
}

async fn closed_preview(
    app: &tauri::AppHandle,
    request: &ToolRequest,
) -> Result<ToolPreview, ToolRefusal> {
    if request.name == CLOSED {
        let limit = closed_limit(&request.args)?;
        return Ok(ToolPreview {
            label: "List closed tabs".to_owned(),
            rows: vec![("Closed tabs".to_owned(), limit.to_string())],
            ..Default::default()
        });
    }
    let id = reopen_id(&request.args)?;
    let tabs = closed_tabs(app, request.profile).await?;
    Ok(reopen_preview(pick(&tabs, id.as_deref())?))
}

async fn closed_run(
    app: &tauri::AppHandle,
    request: &ToolRequest,
) -> Result<ToolOutput, ToolRefusal> {
    let content = if request.name == CLOSED {
        let limit = closed_limit(&request.args)?;
        closed_text(&closed_tabs(app, request.profile).await?, limit)
    } else {
        let id = reopen_id(&request.args)?;
        // Looked up again now: a tab reopened since the preview is NotFound.
        let tabs = closed_tabs(app, request.profile).await?;
        let id = pick(&tabs, id.as_deref())?.id.clone();
        match history_send(app, request.profile, HistoryCall::ReopenClosed { id }).await? {
            HistoryResponse::Reopened => "Asked to reopen the tab.".to_owned(),
            _ => return Err(ToolRefusal::Unavailable),
        }
    };
    Ok(ToolOutput {
        content,
        // The undo of a reopened tab is not in the undo log.
        undo: None,
    })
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
    let group = json!({
        "type": "string",
        "maxLength": MAX_TAB_ID,
        "description": "A group id exactly as list_all_tabs printed it."
    });
    let group_or_none = json!({
        "type": ["string", "null"],
        "maxLength": MAX_TAB_ID,
        "description": "A group id exactly as list_all_tabs printed it, or null for no group."
    });
    let name = json!({
        "type": "string",
        "minLength": 1,
        "maxLength": NAME_ARG_CHARS,
        "description": "The group's name."
    });
    let tabs = json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_GROUP_TABS,
        "items": {"type": "string", "maxLength": MAX_TAB_ID},
        "description": "Tab ids exactly as list_all_tabs printed them."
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
        spec(
            GROUP_CREATE,
            "Put 1 to 50 open tabs of the Space in front into one new group with a name. Use tab ids from list_all_tabs.",
            json!({"tabs": tabs.clone(), "name": name.clone()}),
            &["tabs", "name"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            GROUP_RENAME,
            "Rename one tab group. Use a group id from list_all_tabs.",
            json!({"group": group.clone(), "name": name}),
            &["group", "name"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            GROUP_END,
            "End one tab group; its tabs stay open. Use a group id from list_all_tabs.",
            json!({"group": group.clone()}),
            &["group"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            GROUP_MOVE,
            "Move 1 to 50 open tabs into one group, or out of their group with group null. Use ids from list_all_tabs.",
            json!({"tabs": tabs, "group": group_or_none}),
            &["tabs", "group"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            GROUP_CLOSE,
            "Close one tab group and all its tabs. Use a group id from list_all_tabs.",
            json!({"group": group}),
            &["group"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            CLOSED,
            "List recently closed tabs: id | title | site | time.",
            json!({"limit": {"type": "integer", "minimum": 1, "maximum": MAX_CLOSED}}),
            &[],
            Source::Browser,
            Risk::ReadPrivate,
        ),
        spec(
            REOPEN,
            "Reopen a closed tab by its tabs_closed id, or the last one without id.",
            json!({"id": {"type": "string", "maxLength": MAX_CLOSED_ID}}),
            &[],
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
            if GROUP_NAMES.contains(&request.name.as_str()) {
                return group_preview(request);
            }
            if CLOSED_NAMES.contains(&request.name.as_str()) {
                return closed_preview(&self.app, request).await;
            }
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
            if GROUP_NAMES.contains(&request.name.as_str()) {
                return group_run(&self.app, request).await;
            }
            if CLOSED_NAMES.contains(&request.name.as_str()) {
                return closed_run(&self.app, request).await;
            }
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
        for tool in TAB_NAMES {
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
        for tool in TAB_NAMES {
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
            let risk = if spec.def.name == CLOSED {
                Risk::ReadPrivate
            } else {
                Risk::Change
            };
            assert_eq!(spec.risk, risk, "{}", spec.def.name);
        }
    }

    #[test]
    fn a_tab_of_another_space_is_out_of_reach_for_every_action_but_split() {
        let (here, there) = (SpaceId::generate(), SpaceId::generate());
        let other = row(&tab_id(), &there);
        for tool in TAB_NAMES {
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
    fn ended_groups_are_made_again_after_the_order_is_back() {
        let space = SpaceId::generate();
        let (a, b, c) = (tab_id(), tab_id(), tab_id());
        let rows = [row(&a, &space), row(&b, &space), row(&c, &space)];
        let gid = group_id();
        let groups = [group_of(&gid, &space, &[&a, &b])];
        let named = [a.to_string(), b.to_string()];
        let layout = layout_of(&rows, &groups, &named, |_, _| true);
        assert_eq!(layout.tabs.len(), 2);
        assert_eq!(layout.tabs[1].behind, Some((c.to_string(), None::<String>)));
        let present: HashSet<String> = rows.iter().map(|row| row.id.clone()).collect();
        let steps = put_back(&layout.tabs, &layout.groups, &present, &HashMap::new());
        assert_eq!(
            steps,
            vec![
                Put::Root {
                    tab: b.to_string(),
                    before: Some(c.to_string())
                },
                Put::Root {
                    tab: a.to_string(),
                    before: Some(b.to_string())
                },
                Put::Create {
                    tabs: named.to_vec(),
                    name: "Work".to_owned()
                },
            ]
        );
        // The group still stands: the tab goes back into it, before its old neighbour.
        let standing = HashMap::from([(gid.to_string(), "Work".to_owned())]);
        let one = layout_of(&rows, &groups, &named[..1], |_, _| true);
        assert_eq!(
            put_back(&one.tabs, &one.groups, &present, &standing),
            vec![Put::Into {
                tab: a.to_string(),
                group: gid.to_string(),
                before: Some(b.to_string())
            }]
        );
    }

    #[test]
    fn the_rows_name_these_tools_in_the_change_group() {
        assert_eq!(ROWS.len(), NAMES.len());
        for row in ROWS {
            let group = if row.inner == CLOSED {
                "tabs_find"
            } else {
                "tabs_change"
            };
            assert_eq!(row.group, group);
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
            .map(|name| {
                let risk = if *name == CLOSED {
                    Risk::ReadPrivate
                } else {
                    Risk::Change
                };
                (*name, Source::Browser, risk)
            })
            .collect();
        assert_eq!(seen, expected);
        for tool in &specs {
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
            assert_eq!(
                tool.def.schema["required"],
                required_of(&tool.def.name),
                "{}",
                tool.def.name
            );
        }
    }

    /// The `required` list each tool's schema must have.
    fn required_of(tool: &str) -> Value {
        match tool {
            MUTE | ESSENTIAL => json!(["tab", "on"]),
            GROUP_CREATE => json!(["tabs", "name"]),
            GROUP_RENAME => json!(["group", "name"]),
            GROUP_END | GROUP_CLOSE => json!(["group"]),
            GROUP_MOVE => json!(["tabs", "group"]),
            CLOSED | REOPEN => json!([]),
            _ => json!(["tab"]),
        }
    }

    fn group_id() -> ItemId {
        ItemId::generate()
    }

    /// A group `id` of `space` holding `tabs`, as the listing of that Space shows it.
    fn group_of(id: &ItemId, space: &SpaceId, tabs: &[&ItemId]) -> GroupInfo {
        GroupInfo {
            id: id.to_string(),
            space: space.to_string(),
            name: "Work".to_owned(),
            tabs: tabs.iter().map(|tab| tab.to_string()).collect(),
        }
    }

    /// The group command a shell command carries, if it is one.
    fn as_group(command: &zephium_app::Command) -> Option<zephium_app::GroupCommand> {
        match command {
            zephium_app::Command::Space(space) => match space.as_ref() {
                zephium_app::SpaceCommand::Group(group) => Some(group.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    #[test]
    fn group_calls_take_only_their_own_closed_arguments() {
        let (tab, group) = (tab_id(), group_id());
        assert_eq!(
            parse_group(
                GROUP_CREATE,
                &json!({ "tabs": [tab.to_string()], "name": "Work" })
            ),
            Ok(GroupCall::Create {
                tabs: vec![tab],
                name: "Work".to_owned()
            })
        );
        assert_eq!(
            parse_group(GROUP_END, &json!({ "group": group.to_string() })),
            Ok(GroupCall::End { group })
        );
        assert_eq!(
            parse_group(
                GROUP_MOVE,
                &json!({ "tabs": [tab.to_string()], "group": null })
            ),
            Ok(GroupCall::Move {
                tabs: vec![tab],
                group: None
            })
        );
        assert_eq!(
            parse_group(
                GROUP_MOVE,
                &json!({ "tabs": [tab.to_string()], "group": group.to_string() })
            ),
            Ok(GroupCall::Move {
                tabs: vec![tab],
                group: Some(group)
            })
        );
        let long = "x".repeat(NAME_ARG_CHARS + 1);
        let many: Vec<String> = (0..=MAX_GROUP_TABS)
            .map(|_| group_id().to_string())
            .collect();
        for (tool, bad, refusal) in [
            (
                GROUP_CREATE,
                json!({ "tabs": [], "name": "A" }),
                ToolRefusal::Argument("tabs"),
            ),
            (
                GROUP_CREATE,
                json!({ "tabs": many, "name": "A" }),
                ToolRefusal::Argument("tabs"),
            ),
            (
                GROUP_CREATE,
                json!({ "tabs": ["nope"], "name": "A" }),
                ToolRefusal::Argument("tabs"),
            ),
            (
                GROUP_CREATE,
                json!({ "tabs": [tab.to_string()], "name": "" }),
                ToolRefusal::Argument("name"),
            ),
            (
                GROUP_CREATE,
                json!({ "tabs": [tab.to_string()], "name": long }),
                ToolRefusal::Argument("name"),
            ),
            (
                GROUP_CREATE,
                json!({ "tabs": [tab.to_string()], "name": "A", "group": group.to_string() }),
                ToolRefusal::Invalid,
            ),
            (
                GROUP_RENAME,
                json!({ "group": "nope", "name": "A" }),
                ToolRefusal::Argument("group"),
            ),
            (
                GROUP_RENAME,
                json!({ "group": group.to_string() }),
                ToolRefusal::Argument("name"),
            ),
            (
                GROUP_END,
                json!({ "group": 5 }),
                ToolRefusal::Argument("group"),
            ),
            (GROUP_END, json!({}), ToolRefusal::Argument("group")),
            (
                GROUP_CLOSE,
                json!({ "group": group.to_string(), "extra": 1 }),
                ToolRefusal::Invalid,
            ),
            (
                GROUP_MOVE,
                json!({ "tabs": [tab.to_string()] }),
                ToolRefusal::Argument("group"),
            ),
            (
                GROUP_MOVE,
                json!({ "tabs": [tab.to_string()], "group": 5 }),
                ToolRefusal::Argument("group"),
            ),
            (
                GROUP_MOVE,
                json!({ "tabs": [tab.to_string()], "group": "nope" }),
                ToolRefusal::Argument("group"),
            ),
            (
                "tab_group_end_all",
                json!({ "group": group.to_string() }),
                ToolRefusal::Invalid,
            ),
        ] {
            assert_eq!(parse_group(tool, &bad), Err(refusal), "{tool} {bad}");
        }
    }

    #[test]
    fn a_group_call_counts_what_it_changes_and_refuses_what_is_not_listed() {
        let (home, away) = (SpaceId::generate(), SpaceId::generate());
        let here = home.to_string();
        let (a, b, c) = (tab_id(), tab_id(), tab_id());
        let rows = [row(&a, &home), row(&b, &home), row(&c, &away)];
        let gid = group_id();
        let groups = [group_of(&gid, &home, &[&a, &b])];
        let gid_text = gid.to_string();

        let two = json!({ "tabs": [a.to_string(), b.to_string()], "name": "New" });
        let checked = check_group(GROUP_CREATE, &two, &here, &rows, &groups).unwrap();
        assert_eq!((checked.preview.items, checked.away), (2, false));
        assert_eq!(checked.preview.label, "Group tabs");
        let mixed = json!({ "tabs": [a.to_string(), c.to_string()], "name": "New" });
        assert!(
            check_group(GROUP_CREATE, &mixed, &here, &rows, &groups)
                .unwrap()
                .away
        );
        let stranger = json!({ "tabs": [tab_id().to_string()], "name": "New" });
        assert_eq!(
            check_group(GROUP_CREATE, &stranger, &here, &rows, &groups).err(),
            Some(ToolRefusal::NotFound)
        );

        let close = json!({ "group": gid_text });
        let checked = check_group(GROUP_CLOSE, &close, &here, &rows, &groups).unwrap();
        assert_eq!((checked.preview.items, checked.away), (2, false));
        assert_eq!(checked.preview.label, "Close a tab group and its tabs");
        let checked = check_group(GROUP_END, &close, &here, &rows, &groups).unwrap();
        assert_eq!((checked.preview.items, checked.away), (2, false));
        let rename = json!({ "group": gid.to_string(), "name": "Renamed" });
        let checked = check_group(GROUP_RENAME, &rename, &here, &rows, &groups).unwrap();
        assert_eq!((checked.preview.items, checked.away), (1, false));
        let far = [group_of(&gid, &away, &[&c])];
        assert!(
            check_group(GROUP_CLOSE, &close, &here, &rows, &far)
                .unwrap()
                .away
        );
        assert_eq!(
            check_group(
                GROUP_END,
                &json!({ "group": tab_id().to_string() }),
                &here,
                &rows,
                &groups
            )
            .err(),
            Some(ToolRefusal::NotFound)
        );

        let move_in = json!({ "tabs": [a.to_string()], "group": gid.to_string() });
        let checked = check_group(GROUP_MOVE, &move_in, &here, &rows, &groups).unwrap();
        assert_eq!((checked.preview.items, checked.away), (1, false));
        assert_eq!(checked.preview.label, "Move tabs to a group");
        let move_out = json!({ "tabs": [a.to_string()], "group": null });
        let checked = check_group(GROUP_MOVE, &move_out, &here, &rows, &groups).unwrap();
        assert_eq!(checked.preview.label, "Take tabs out of their group");
        let from_away = json!({ "tabs": [c.to_string()], "group": null });
        assert!(
            check_group(GROUP_MOVE, &from_away, &here, &rows, &groups)
                .unwrap()
                .away
        );
    }

    #[test]
    fn each_group_call_sends_the_command_the_group_menu_sends() {
        use zephium_app::GroupCommand;
        let (a, b, g) = (tab_id(), tab_id(), group_id());
        let name = "Work".to_owned();
        let sent = |call: GroupCall| -> Vec<Option<GroupCommand>> {
            group_commands(call).iter().map(as_group).collect()
        };
        assert_eq!(
            sent(GroupCall::Create {
                tabs: vec![a, b],
                name: name.clone()
            }),
            vec![Some(GroupCommand::Create {
                tabs: vec![a, b],
                name: name.clone()
            })]
        );
        assert_eq!(
            sent(GroupCall::Rename {
                group: g,
                name: name.clone()
            }),
            vec![Some(GroupCommand::Rename {
                group: g,
                name: name.clone()
            })]
        );
        assert_eq!(
            sent(GroupCall::End { group: g }),
            vec![Some(GroupCommand::Ungroup(g))]
        );
        assert_eq!(
            sent(GroupCall::Close { group: g }),
            vec![Some(GroupCommand::Close(g))]
        );
        assert_eq!(
            sent(GroupCall::Move {
                tabs: vec![a, b],
                group: Some(g)
            }),
            vec![
                Some(GroupCommand::MoveTab {
                    tab: a,
                    group: Some(g),
                    before: None
                }),
                Some(GroupCommand::MoveTab {
                    tab: b,
                    group: Some(g),
                    before: None
                }),
            ]
        );
        assert_eq!(
            sent(GroupCall::Move {
                tabs: vec![a],
                group: None
            }),
            vec![Some(GroupCommand::MoveTab {
                tab: a,
                group: None,
                before: None
            })]
        );
    }

    #[test]
    fn the_group_rows_name_the_five_actions_of_the_design() {
        let actions: Vec<(&str, &str)> = ROWS
            .iter()
            .filter(|row| GROUP_NAMES.contains(&row.inner))
            .map(|row| (row.action, row.inner))
            .collect();
        assert_eq!(
            actions,
            vec![
                ("group", GROUP_CREATE),
                ("rename_group", GROUP_RENAME),
                ("end_group", GROUP_END),
                ("move_to_group", GROUP_MOVE),
                ("close_group", GROUP_CLOSE),
            ]
        );
    }

    fn closed(id: &str, title: &str) -> ClosedTabView {
        ClosedTabView {
            id: id.to_owned(),
            url: "https://a.example/secret?q=1".to_owned(),
            title: title.to_owned(),
            icon: None,
        }
    }

    fn closed_id(ms: u128) -> String {
        zephium_core::ids::ClosedSessionId::from(ms << 80).to_string()
    }

    #[test]
    fn the_closed_tab_arguments_are_closed_and_limited() {
        assert_eq!(closed_limit(&Value::Null), Ok(30));
        assert_eq!(closed_limit(&json!({})), Ok(30));
        assert_eq!(closed_limit(&json!({"limit": 5})), Ok(5));
        for bad in [
            json!({"limit": 0}),
            json!({"limit": 31}),
            json!({"limit": "5"}),
        ] {
            assert_eq!(
                closed_limit(&bad),
                Err(ToolRefusal::Argument("limit")),
                "{bad}"
            );
        }
        assert_eq!(closed_limit(&json!({"x": 1})), Err(ToolRefusal::Invalid));

        let id = closed_id(1);
        assert_eq!(reopen_id(&Value::Null), Ok(None));
        assert_eq!(reopen_id(&json!({})), Ok(None));
        assert_eq!(reopen_id(&json!({"id": id})), Ok(Some(id.clone())));
        for bad in [
            json!({"id": ""}),
            json!({"id": "nope"}),
            json!({"id": 3}),
            json!({"id": "a".repeat(MAX_CLOSED_ID + 1)}),
        ] {
            assert_eq!(reopen_id(&bad), Err(ToolRefusal::Argument("id")), "{bad}");
        }
        assert_eq!(reopen_id(&json!({"x": 1})), Err(ToolRefusal::Invalid));
    }

    #[test]
    fn closed_tabs_list_title_host_and_time_but_no_address() {
        // 2026-01-02 03:04:00 UTC in milliseconds.
        let (first, second) = (closed_id(1_767_323_040_000), closed_id(1));
        let tabs = [closed(&first, "A\nB"), closed(&second, "Old")];
        assert_eq!(
            closed_text(&tabs, 1),
            format!("{first} | A B | a.example | 2026-01-02 03:04 UTC")
        );
        assert_eq!(closed_text(&tabs, 30).lines().count(), 2);
        assert!(!closed_text(&tabs, 30).contains("secret"));
        assert_eq!(closed_text(&[], 30), "No closed tabs to reopen.");
    }

    #[test]
    fn reopen_takes_the_named_tab_or_the_last_one_closed() {
        let tabs = [closed(&closed_id(2), "New"), closed(&closed_id(1), "Old")];
        assert_eq!(pick(&tabs, None).map(|tab| tab.title.as_str()), Ok("New"));
        assert_eq!(
            pick(&tabs, Some(&closed_id(1))).map(|tab| tab.title.as_str()),
            Ok("Old")
        );
        assert_eq!(
            pick(&tabs, Some(&closed_id(3))).err(),
            Some(ToolRefusal::NotFound)
        );
        assert_eq!(pick(&[], None).err(), Some(ToolRefusal::NotFound));
        let preview = reopen_preview(&tabs[0]);
        assert_eq!(preview.items, 1);
        assert_eq!(
            preview.rows,
            [("Tab".to_owned(), "a.example - New".to_owned())]
        );
    }
}
