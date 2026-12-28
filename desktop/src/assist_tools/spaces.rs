//! Tools for Spaces (`docs/fork-ai-tools.md`): list the Spaces, make, rename,
//! show and delete one, and move open tabs into one. The Spaces are those of the
//! profile in front and never a private profile's (`spaces::listed`). Every call
//! reads them again in its run, so a Space gone since the preview is `NotFound`.
//! No Space name goes into a log line: the service logs only the tool's name.

use serde_json::{json, Value};
use tauri::Manager as _;
use zephium_app::{Command, SpaceCommand};
use zephium_core::ids::{ItemId, SpaceId};
use zephium_core::spaces::SpaceLook;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::UndoAction;

use super::common::{join_bounded, no_arguments, one_line, private_now, spec};
use crate::page_assist::{all_tabs, TabInfo};
use crate::spaces::{listed, ListedSpace};

const LIST: &str = "spaces_list";
const CREATE: &str = "space_create";
const RENAME: &str = "space_rename";
const SWITCH: &str = "space_switch";
const MOVE_TABS: &str = "tab_to_space";
const DELETE: &str = "space_delete";

/// Longest Space name in characters: 64 of them are at most the shell's 256 bytes.
const MAX_NAME_CHARS: usize = 64;
/// Longest Space or tab id the tools accept, in bytes.
const MAX_ID: usize = 64;
/// Most tabs one `tab_to_space` call moves.
const MAX_MOVE: usize = 50;
/// Longest name on a card or in a line, in characters.
const SHOWN_CHARS: usize = 64;
/// Longest tab title on a card, in characters.
const TITLE_CHARS: usize = 80;
/// Most tab rows the move card shows.
const MAX_TAB_ROWS: usize = 10;

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "tabs_find",
        action: "spaces",
        inner: "spaces_list",
        outside: true,
    },
    Row {
        group: "browser_manage",
        action: "create_space",
        inner: "space_create",
        outside: true,
    },
    Row {
        group: "browser_manage",
        action: "rename_space",
        inner: "space_rename",
        outside: true,
    },
    Row {
        group: "browser_manage",
        action: "switch_space",
        inner: "space_switch",
        outside: true,
    },
    Row {
        group: "tabs_change",
        action: "move_to_space",
        inner: "tab_to_space",
        outside: true,
    },
    Row {
        group: "browser_delete",
        action: "space",
        inner: "space_delete",
        outside: true,
    },
];

pub(crate) struct SpacesTools {
    app: tauri::AppHandle,
}

impl SpacesTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }

    /// Sends one Space command; true when the shell admitted it.
    fn send(&self, command: SpaceCommand) -> bool {
        let handle = self.app.state::<zephium_app::Handle>();
        crate::dispatch_operation(&self.app, &handle, Command::Space(Box::new(command))).accepted
    }

    fn accepted(&self, command: SpaceCommand, said: &str) -> Result<String, ToolRefusal> {
        if self.send(command) {
            Ok(said.to_owned())
        } else {
            Err(ToolRefusal::Unavailable)
        }
    }

    fn move_tabs(&self, tabs: &[ItemId], space: SpaceId) -> Result<String, ToolRefusal> {
        if tabs.is_empty() {
            return Ok("The tabs are already in that Space.".to_owned());
        }
        let mut asked = 0;
        for tab in tabs {
            if self.send(SpaceCommand::MoveTab { tab: *tab, space }) {
                asked += 1;
            }
        }
        if asked == 0 {
            return Err(ToolRefusal::Unavailable);
        }
        Ok(format!(
            "Asked to move {asked} of {} tabs to the Space.",
            tabs.len()
        ))
    }
}

/// What a checked call does. Read again in the run, never kept from the preview.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    List,
    Create {
        name: String,
    },
    Rename {
        id: SpaceId,
        name: String,
        look: SpaceLook,
    },
    Switch(SpaceId),
    MoveTabs {
        tabs: Vec<ItemId>,
        space: SpaceId,
    },
    Delete(SpaceId),
}

/// A call that checked out: what the person sees, and what its run does.
struct Planned {
    preview: ToolPreview,
    step: Step,
}

/// The argument names of a call: a key outside the schema is `Invalid`.
fn keys(args: &Value, allowed: &[&str]) -> Result<(), ToolRefusal> {
    if only_keys(args, allowed) {
        Ok(())
    } else {
        Err(ToolRefusal::Invalid)
    }
}

/// The `name` argument: 1 to 64 characters.
fn name_arg(args: &Value) -> Result<String, ToolRefusal> {
    str_arg(args, "name", MAX_NAME_CHARS).ok_or(ToolRefusal::Argument("name"))
}

/// The `space` argument: an id as spaces_list printed it. Whether it is listed
/// is [`resolve`]'s question.
fn space_arg(args: &Value) -> Result<String, ToolRefusal> {
    str_arg(args, "space", MAX_ID).ok_or(ToolRefusal::Argument("space"))
}

/// The `tabs` argument: 1 to 50 tab ids of this app, a repeated one counted once.
fn tabs_arg(args: &Value) -> Result<Vec<ItemId>, ToolRefusal> {
    let refused = ToolRefusal::Argument("tabs");
    let list = args.get("tabs").and_then(Value::as_array).ok_or(refused)?;
    if !(1..=MAX_MOVE).contains(&list.len()) {
        return Err(refused);
    }
    let mut tabs = Vec::with_capacity(list.len());
    for value in list {
        let id = value
            .as_str()
            .filter(|text| text.len() <= MAX_ID)
            .and_then(ItemId::parse)
            .ok_or(refused)?;
        if !tabs.contains(&id) {
            tabs.push(id);
        }
    }
    Ok(tabs)
}

/// The listed Space with this id, or `NotFound`. A Space deleted since the
/// preview, or a private one, is absent from the list.
fn resolve<'a>(spaces: &'a [ListedSpace], id: &str) -> Result<&'a ListedSpace, ToolRefusal> {
    spaces
        .iter()
        .find(|space| space.id == id)
        .ok_or(ToolRefusal::NotFound)
}

fn space_id(space: &ListedSpace) -> Result<SpaceId, ToolRefusal> {
    SpaceId::parse(&space.id).ok_or(ToolRefusal::NotFound)
}

fn field(label: &str, value: &str) -> (String, String) {
    (label.to_owned(), one_line(value, SHOWN_CHARS))
}

fn preview(label: &str, rows: Vec<(String, String)>, items: u32) -> ToolPreview {
    ToolPreview {
        label: label.to_owned(),
        rows,
        body: None,
        items,
    }
}

/// `host - title` of a tab, as the move card shows it.
fn tab_text(tab: &TabInfo) -> String {
    let host = one_line(&tab.host, 100);
    let title = one_line(&tab.title, TITLE_CHARS);
    match (host.is_empty(), title.is_empty()) {
        (false, false) => format!("{host} - {title}"),
        (false, true) => host,
        (true, false) => title,
        (true, true) => "Untitled".to_owned(),
    }
}

/// `<space id> | <name> | <tabs> tabs | shown or not shown`, one line per Space.
fn list_text(spaces: &[ListedSpace]) -> String {
    if spaces.is_empty() {
        return "No Spaces are listed.".to_owned();
    }
    let lines: Vec<String> = spaces
        .iter()
        .map(|space| {
            format!(
                "{} | {} | {} tabs | {}",
                space.id,
                one_line(&space.name, SHOWN_CHARS),
                space.tabs,
                if space.active { "shown" } else { "not shown" },
            )
        })
        .collect();
    join_bounded(&lines)
}

/// Validates the call against the listed Spaces and the profile's tabs, and
/// describes it. Pure: no shell, no window state.
fn check(
    tool: &str,
    args: &Value,
    spaces: &[ListedSpace],
    tabs: &[TabInfo],
) -> Result<Planned, ToolRefusal> {
    match tool {
        LIST => {
            if !no_arguments(args) {
                return Err(ToolRefusal::Invalid);
            }
            Ok(Planned {
                preview: preview("List the Spaces", Vec::new(), 0),
                step: Step::List,
            })
        }
        CREATE => {
            keys(args, &["name"])?;
            let name = name_arg(args)?;
            Ok(Planned {
                preview: preview("Make a Space", vec![field("Name", &name)], 1),
                step: Step::Create { name },
            })
        }
        RENAME => {
            keys(args, &["space", "name"])?;
            let id = space_arg(args)?;
            let name = name_arg(args)?;
            let space = resolve(spaces, &id)?;
            Ok(Planned {
                preview: preview(
                    "Rename a Space",
                    vec![field("Space", &space.name), field("New name", &name)],
                    1,
                ),
                step: Step::Rename {
                    id: space_id(space)?,
                    name,
                    look: space.look.clone(),
                },
            })
        }
        SWITCH => {
            keys(args, &["space"])?;
            let id = space_arg(args)?;
            let space = resolve(spaces, &id)?;
            Ok(Planned {
                preview: preview("Show a Space", vec![field("Space", &space.name)], 1),
                step: Step::Switch(space_id(space)?),
            })
        }
        MOVE_TABS => {
            keys(args, &["tabs", "space"])?;
            let wanted = tabs_arg(args)?;
            let id = space_arg(args)?;
            let target = resolve(spaces, &id)?;
            // A tab already in the Space is not a change, so it is not counted.
            let mut moving = Vec::new();
            let mut tab_rows = Vec::new();
            for tab in &wanted {
                let info = tabs
                    .iter()
                    .find(|info| info.id == tab.to_string())
                    .ok_or(ToolRefusal::NotFound)?;
                if info.space != target.id {
                    moving.push(*tab);
                    if tab_rows.len() < MAX_TAB_ROWS {
                        tab_rows.push(("Tab".to_owned(), tab_text(info)));
                    }
                }
            }
            let count = moving.len();
            let label = if count == 1 {
                "Move a tab to a Space".to_owned()
            } else {
                format!("Move {count} tabs to a Space")
            };
            let mut rows = vec![field("Space", &target.name)];
            rows.extend(tab_rows);
            Ok(Planned {
                preview: preview(&label, rows, u32::try_from(count).unwrap_or(u32::MAX)),
                step: Step::MoveTabs {
                    tabs: moving,
                    space: space_id(target)?,
                },
            })
        }
        DELETE => {
            keys(args, &["space"])?;
            let id = space_arg(args)?;
            let space = resolve(spaces, &id)?;
            if spaces.len() < 2 {
                // The last Space stays: a profile needs one.
                return Err(ToolRefusal::Argument("space"));
            }
            Ok(Planned {
                preview: preview(
                    "Delete a Space and its tabs",
                    vec![
                        field("Space", &space.name),
                        ("Tabs".to_owned(), space.tabs.to_string()),
                    ],
                    1,
                ),
                step: Step::Delete(space_id(space)?),
            })
        }
        _ => Err(ToolRefusal::Invalid),
    }
}

fn space_schema() -> Value {
    json!({
        "type": "string",
        "maxLength": MAX_ID,
        "description": "A Space id exactly as spaces_list printed it."
    })
}

fn name_schema() -> Value {
    json!({
        "type": "string",
        "maxLength": MAX_NAME_CHARS,
        "description": "The Space's name."
    })
}

fn tabs_schema() -> Value {
    json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_MOVE,
        "items": {"type": "string", "maxLength": MAX_ID},
        "description": "Tab ids exactly as list_all_tabs printed them."
    })
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    vec![
        spec(
            LIST,
            "List the Spaces of this profile: id, name, tab count, and whether it is shown.",
            json!({}),
            &[],
            Source::Browser,
            Risk::Read,
        ),
        spec(
            CREATE,
            "Make a Space with the default look.",
            json!({"name": name_schema()}),
            &["name"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            RENAME,
            "Rename a Space; its look stays. Use an id from spaces_list.",
            json!({"space": space_schema(), "name": name_schema()}),
            &["space", "name"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            SWITCH,
            "Show a Space. Use an id from spaces_list.",
            json!({"space": space_schema()}),
            &["space"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            MOVE_TABS,
            "Move open tabs into a Space. Use tab ids from list_all_tabs and a Space id from spaces_list.",
            json!({"tabs": tabs_schema(), "space": space_schema()}),
            &["tabs", "space"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            DELETE,
            "Delete a Space and close its tabs. Use an id from spaces_list.",
            json!({"space": space_schema()}),
            &["space"],
            Source::Browser,
            Risk::Destructive,
        ),
    ]
}

impl AppTools for SpacesTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            let planned = check(
                &request.name,
                &request.args,
                &listed(),
                &all_tabs(&request.profile),
            )?;
            Ok(planned.preview)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            // Read again now, not as the preview did: a Space deleted since then
            // is NotFound here.
            let spaces = listed();
            let planned = check(
                &request.name,
                &request.args,
                &spaces,
                &all_tabs(&request.profile),
            )?;
            let mut undo = None;
            let content = match planned.step {
                Step::List => list_text(&spaces),
                Step::Create { name } => self.accepted(
                    SpaceCommand::Create {
                        name,
                        look: SpaceLook::default(),
                    },
                    "Asked to make the Space.",
                )?,
                Step::Rename { id, name, look } => self.accepted(
                    SpaceCommand::Update { id, name, look },
                    "Asked to rename the Space. Its look stays.",
                )?,
                Step::Switch(id) => {
                    self.accepted(SpaceCommand::Switch(id), "Asked to show the Space.")?
                }
                Step::MoveTabs { tabs, space } => {
                    let named: Vec<String> = tabs.iter().map(ToString::to_string).collect();
                    let layout = super::tabs::remember(&request.profile, &named);
                    undo = Some(UndoAction::Tabs(layout));
                    self.move_tabs(&tabs, space)?
                }
                Step::Delete(id) => self.accepted(
                    SpaceCommand::Delete(id),
                    "Asked to delete the Space. Its tabs close.",
                )?,
            };
            Ok(ToolOutput {
                content,
                // Only a tab move can be put back.
                undo,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space(id: &str, name: &str, tabs: u32, active: bool) -> ListedSpace {
        ListedSpace {
            id: id.to_owned(),
            name: name.to_owned(),
            tabs,
            look: SpaceLook {
                color: 4,
                ..SpaceLook::default()
            },
            active,
        }
    }

    fn tab_in(id: &ItemId, space: &str) -> TabInfo {
        TabInfo {
            id: id.to_string(),
            space: space.to_owned(),
            host: "a.example".to_owned(),
            title: "Page".to_owned(),
        }
    }

    #[test]
    fn the_list_takes_no_arguments_and_an_unknown_tool_is_invalid() {
        assert!(check(LIST, &json!({}), &[], &[]).is_ok());
        assert_eq!(
            check(LIST, &json!({"space": "x"}), &[], &[]).map(|_| ()),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            check("space_nuke", &json!({}), &[], &[]).map(|_| ()),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn the_name_argument_is_checked_first() {
        let spaces = [space(&SpaceId::generate().to_string(), "Home", 1, true)];
        let long = "x".repeat(MAX_NAME_CHARS + 1);
        for args in [
            json!({}),
            json!({"name": ""}),
            json!({"name": long}),
            json!({"name": 5}),
        ] {
            assert_eq!(
                check(CREATE, &args, &spaces, &[]).map(|_| ()),
                Err(ToolRefusal::Argument("name")),
                "{args}"
            );
        }
        assert_eq!(
            check(CREATE, &json!({"name": "Work", "extra": 1}), &spaces, &[]).map(|_| ()),
            Err(ToolRefusal::Invalid)
        );
        assert!(check(CREATE, &json!({"name": "Work"}), &spaces, &[]).is_ok());
    }

    #[test]
    fn a_missing_or_wrong_space_argument_is_refused_by_name() {
        let spaces = [space(&SpaceId::generate().to_string(), "Home", 1, true)];
        let too_long = "x".repeat(MAX_ID + 1);
        for (tool, args) in [
            (RENAME, json!({"name": "New"})),
            (RENAME, json!({"space": too_long, "name": "New"})),
            (RENAME, json!({"space": 3, "name": "New"})),
            (SWITCH, json!({})),
            (SWITCH, json!({"space": too_long})),
            (SWITCH, json!({"space": 3})),
            (DELETE, json!({})),
            (DELETE, json!({"space": too_long})),
            (DELETE, json!({"space": 3})),
        ] {
            assert_eq!(
                check(tool, &args, &spaces, &[]).map(|_| ()),
                Err(ToolRefusal::Argument("space")),
                "{tool} {args}"
            );
        }
        // A name in a switch or a delete is not in its schema.
        assert_eq!(
            check(SWITCH, &json!({"space": 3, "name": "x"}), &spaces, &[]).map(|_| ()),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_space_that_is_not_listed_is_not_found_for_every_change() {
        let listed_id = SpaceId::generate().to_string();
        let spaces = [space(&listed_id, "Home", 1, true)];
        // A private Space, or one deleted since the preview: neither is listed.
        let stranger = SpaceId::generate().to_string();
        let tab = ItemId::generate();
        let tabs = [tab_in(&tab, &listed_id)];
        let cases = [
            (RENAME, json!({"space": stranger, "name": "New"})),
            (SWITCH, json!({"space": stranger})),
            (DELETE, json!({"space": stranger})),
            (
                MOVE_TABS,
                json!({"tabs": [tab.to_string()], "space": stranger}),
            ),
        ];
        for (tool, args) in cases {
            assert_eq!(
                check(tool, &args, &spaces, &tabs).map(|_| ()),
                Err(ToolRefusal::NotFound),
                "{tool}"
            );
        }
        assert!(check(SWITCH, &json!({"space": listed_id}), &spaces, &tabs).is_ok());
    }

    #[test]
    fn a_rename_keeps_the_look_the_list_shows() {
        let id = SpaceId::generate().to_string();
        let spaces = [space(&id, "Home", 1, true)];
        let planned = check(RENAME, &json!({"space": id, "name": "Work"}), &spaces, &[]).unwrap();
        assert_eq!(
            planned.step,
            Step::Rename {
                id: SpaceId::parse(&id).unwrap(),
                name: "Work".to_owned(),
                look: spaces[0].look.clone(),
            }
        );
        assert_eq!(
            planned.preview.rows,
            vec![
                ("Space".to_owned(), "Home".to_owned()),
                ("New name".to_owned(), "Work".to_owned()),
            ]
        );
    }

    #[test]
    fn the_delete_card_names_the_space_and_its_tabs_and_the_last_space_stays() {
        let home = SpaceId::generate().to_string();
        let work = SpaceId::generate().to_string();
        let spaces = [
            space(&home, "Home", 3, true),
            space(&work, "Work", 5, false),
        ];
        let planned = check(DELETE, &json!({"space": home}), &spaces, &[]).unwrap();
        assert_eq!(
            planned.preview.rows,
            vec![
                ("Space".to_owned(), "Home".to_owned()),
                ("Tabs".to_owned(), "3".to_owned()),
            ]
        );
        assert_eq!(planned.preview.items, 1);
        assert_eq!(
            check(DELETE, &json!({"space": work}), &spaces[1..], &[]).map(|_| ()),
            Err(ToolRefusal::Argument("space"))
        );
    }

    #[test]
    fn moving_tabs_counts_only_the_tabs_that_change_space() {
        let target = SpaceId::generate().to_string();
        let other = SpaceId::generate().to_string();
        let spaces = [
            space(&target, "Work", 1, false),
            space(&other, "Home", 2, true),
        ];
        let (moving_a, staying, moving_b) =
            (ItemId::generate(), ItemId::generate(), ItemId::generate());
        let tabs = [
            tab_in(&moving_a, &other),
            tab_in(&staying, &target),
            tab_in(&moving_b, &other),
        ];
        // A repeated tab counts once.
        let args = json!({
            "tabs": [
                moving_a.to_string(),
                staying.to_string(),
                moving_b.to_string(),
                moving_a.to_string()
            ],
            "space": target
        });
        let planned = check(MOVE_TABS, &args, &spaces, &tabs).unwrap();
        assert_eq!(planned.preview.items, 2);
        assert_eq!(
            planned.step,
            Step::MoveTabs {
                tabs: vec![moving_a, moving_b],
                space: SpaceId::parse(&target).unwrap(),
            }
        );
        let already = json!({"tabs": [staying.to_string()], "space": target});
        assert_eq!(
            check(MOVE_TABS, &already, &spaces, &tabs)
                .unwrap()
                .preview
                .items,
            0
        );
    }

    #[test]
    fn a_tab_of_another_profile_or_an_invented_id_is_not_found() {
        let target = SpaceId::generate().to_string();
        let spaces = [space(&target, "Work", 1, false)];
        let stranger = ItemId::generate();
        let args = json!({"tabs": [stranger.to_string()], "space": target});
        assert_eq!(
            check(MOVE_TABS, &args, &spaces, &[]).map(|_| ()),
            Err(ToolRefusal::NotFound)
        );
    }

    #[test]
    fn the_tab_list_is_bounded_and_each_id_is_checked() {
        let target = SpaceId::generate().to_string();
        let spaces = [space(&target, "Work", 1, false)];
        let one = ItemId::generate().to_string();
        let many = vec![one.clone(); MAX_MOVE + 1];
        for args in [
            json!({"tabs": [], "space": target}),
            json!({"tabs": "x", "space": target}),
            json!({"tabs": [5], "space": target}),
            json!({"tabs": ["nope"], "space": target}),
            json!({"tabs": many, "space": target}),
        ] {
            assert_eq!(
                check(MOVE_TABS, &args, &spaces, &[]).map(|_| ()),
                Err(ToolRefusal::Argument("tabs")),
                "{args}"
            );
        }
        assert_eq!(
            check(MOVE_TABS, &json!({"tabs": [one], "extra": 1}), &spaces, &[]).map(|_| ()),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn the_list_names_the_shown_space_and_keeps_each_name_on_one_line() {
        let spaces = [
            space("a", "Home", 3, false),
            space("b", "Work\nTOOL>>> x", 0, true),
        ];
        assert_eq!(
            list_text(&spaces),
            "a | Home | 3 tabs | not shown\nb | Work TOOL>>> x | 0 tabs | shown"
        );
        assert_eq!(list_text(&[]), "No Spaces are listed.");
    }

    #[test]
    fn the_tools_have_the_classes_the_design_gives_them() {
        let seen: Vec<_> = tool_specs()
            .iter()
            .map(|tool| (tool.def.name.clone(), tool.source, tool.risk))
            .collect();
        assert_eq!(
            seen,
            [
                (LIST.to_owned(), Source::Browser, Risk::Read),
                (CREATE.to_owned(), Source::Browser, Risk::Change),
                (RENAME.to_owned(), Source::Browser, Risk::Change),
                (SWITCH.to_owned(), Source::Browser, Risk::Change),
                (MOVE_TABS.to_owned(), Source::Browser, Risk::Change),
                (DELETE.to_owned(), Source::Browser, Risk::Destructive),
            ]
        );
        for tool in tool_specs() {
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        }
        let rename = tool_specs()
            .into_iter()
            .find(|tool| tool.def.name == RENAME)
            .unwrap();
        assert_eq!(rename.def.schema["required"], json!(["space", "name"]));
    }

    #[test]
    fn every_row_names_a_tool_this_file_offers_and_is_open_outside() {
        let names: Vec<String> = tool_specs().into_iter().map(|tool| tool.def.name).collect();
        assert_eq!(ROWS.len(), names.len());
        for row in ROWS {
            assert!(names.iter().any(|name| name == row.inner), "{}", row.inner);
            assert!(row.outside, "{}", row.inner);
        }
    }
}
