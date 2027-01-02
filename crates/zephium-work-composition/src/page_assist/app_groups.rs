//! Group tools (see `docs/fork-ai-tools.md`): a model sees a few tools with an
//! `action` argument, and every call is turned back into the inner tool before
//! any check. A group is only a name; risk, card, limits, log and undo are
//! always those of the inner tool.

use serde_json::{json, Map, Value};
use zephium_core::work::model::WorkModelTool;

use super::app_tools::{Risk, ToolSpec};

/// The argument of a group tool that names the inner tool.
const ACTION: &str = "action";

/// Which connection or part of the app a group belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Area {
    Mail,
    Calendar,
    Browser,
    Personal,
}

/// One action of a group, kept in the file of the inner tool.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub group: &'static str,
    pub action: &'static str,
    pub inner: &'static str,
    /// Whether outside AI apps get the action too.
    pub outside: bool,
}

/// One group tool.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Group {
    pub name: &'static str,
    pub area: Area,
    /// Whether Ask Zephium starts without it.
    pub on_demand: bool,
    pub description: &'static str,
}

const fn group(
    name: &'static str,
    area: Area,
    on_demand: bool,
    description: &'static str,
) -> Group {
    Group {
        name,
        area,
        on_demand,
        description,
    }
}

/// Every group, in the order the tools are offered.
pub const GROUPS: &[Group] = &[
    group("mail_find", Area::Mail, false, "Find and read mail."),
    group("mail_sort", Area::Mail, false, "Sort and mark mail."),
    group("mail_write", Area::Mail, false, "Write mail drafts."),
    group("mail_send", Area::Mail, true, "Send mail, now or later."),
    group(
        "mail_look",
        Area::Mail,
        true,
        "Look up invitations, drafts, attachments, contacts, rules, snoozed and scheduled mail.",
    ),
    group(
        "mail_manage",
        Area::Mail,
        true,
        "Attach and save files, manage folders, contacts and scheduled mail.",
    ),
    group(
        "mail_delete",
        Area::Mail,
        true,
        "Delete mail for good, change filter rules.",
    ),
    group(
        "calendar_find",
        Area::Calendar,
        false,
        "Find and read events.",
    ),
    group(
        "calendar_change",
        Area::Calendar,
        false,
        "Create and change events.",
    ),
    group("calendar_delete", Area::Calendar, true, "Delete events."),
    group(
        "calendar_invite",
        Area::Calendar,
        true,
        "Invite guests, answer invitations.",
    ),
    group(
        "calendar_manage",
        Area::Calendar,
        true,
        "Copy and move events, manage calendars.",
    ),
    group("tabs_find", Area::Browser, false, "Find open tabs."),
    group(
        "tabs_change",
        Area::Browser,
        false,
        "Open, move and close tabs.",
    ),
    group(
        "saved_find",
        Area::Browser,
        false,
        "Find saved and visited items.",
    ),
    group(
        "saved_change",
        Area::Browser,
        true,
        "Change bookmarks and the reading list.",
    ),
    group(
        "browser_manage",
        Area::Browser,
        true,
        "Manage Spaces and downloads, translate, screenshot.",
    ),
    group(
        "browser_delete",
        Area::Browser,
        true,
        "Delete Spaces and bookmark folders.",
    ),
    group("page_tools", Area::Browser, true, "Read more from pages."),
    group(
        "personal_find",
        Area::Personal,
        false,
        "Find notes and tasks.",
    ),
    group(
        "personal_change",
        Area::Personal,
        false,
        "Create and change notes and tasks.",
    ),
    group(
        "app_control",
        Area::Personal,
        true,
        "Open a view, change a setting, focus timer.",
    ),
];

fn find_spec<'a>(specs: &'a [ToolSpec], name: &str) -> Option<&'a ToolSpec> {
    specs.iter().find(|spec| spec.def.name == name)
}

fn properties(spec: &ToolSpec) -> impl Iterator<Item = (&String, &Value)> {
    spec.def
        .schema
        .get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
}

/// The arguments of a tool: `needed, optional?`.
fn arguments(spec: &ToolSpec) -> String {
    let required: Vec<&str> = spec
        .def
        .schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let optional = properties(spec)
        .map(|(name, _)| name.as_str())
        .filter(|name| !required.contains(name))
        .map(|name| format!("{name}?"));
    required
        .iter()
        .map(|name| (*name).to_owned())
        .chain(optional)
        .collect::<Vec<String>>()
        .join(", ")
}

/// `copy, move(uid, to); flag(uid, to?)`: actions with the same arguments
/// share one entry, at the place of the first.
fn signatures(actions: &[(&'static str, &ToolSpec)]) -> String {
    let mut entries: Vec<(Vec<&str>, String)> = Vec::new();
    for (action, spec) in actions {
        let arguments = arguments(spec);
        match entries.iter_mut().find(|(_, known)| *known == arguments) {
            Some((names, _)) => names.push(action),
            None => entries.push((vec![action], arguments)),
        }
    }
    entries
        .iter()
        .map(|(names, arguments)| format!("{}({arguments})", names.join(", ")))
        .collect::<Vec<String>>()
        .join("; ")
}

/// How much a schema lets through; the greater one is the wider one.
fn width(schema: &Value) -> (u64, u64, u64, i64) {
    let limit = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| schema.get(*key).and_then(Value::as_u64))
            .unwrap_or(u64::MAX)
    };
    let choices = schema
        .get("enum")
        .and_then(Value::as_array)
        .map_or(u64::MAX, |values| values.len() as u64);
    let minimum = schema
        .get("minimum")
        .and_then(Value::as_i64)
        .unwrap_or(i64::MIN);
    (
        choices,
        limit(&["maxLength", "maxItems"]),
        limit(&["maximum"]),
        minimum.saturating_neg(),
    )
}

/// Whether two schemas differ in more than their description.
fn differs(a: &Value, b: &Value) -> bool {
    let bare = |value: &Value| {
        let mut value = value.clone();
        if let Some(object) = value.as_object_mut() {
            object.remove("description");
        }
        value
    };
    bare(a) != bare(b)
}

/// Names and ids a model copies from a result and never makes up, so their
/// length limit tells it nothing.
const COPIED: &[&str] = &[
    "account",
    "base_revision",
    "calendar",
    "expected_revision",
    "folder",
    "group",
    "id",
    "label",
    "list",
    "space",
    "tab",
    "to_folder",
    "uid",
];

/// Whether a text argument needs no length limit for a model: a copied name or
/// id, or a date whose description already gives its exact form.
fn limit_is_idle(name: &str, schema: &Value) -> bool {
    COPIED.contains(&name)
        || schema
            .get("description")
            .and_then(Value::as_str)
            .is_some_and(|text| text.starts_with("YYYY-MM-DD"))
}

/// A schema without the bounds that tell a model nothing: the largest number an
/// id can have, a maximum next to a list of choices, the length limit of a text
/// that [`limit_is_idle`] names, a list or text that may not be empty, an empty list of
/// required names and the mark of a closed object. The inner tool still checks
/// all of them.
fn slim(schema: &Value) -> Value {
    match schema {
        Value::Object(object) => {
            let idle = |key: &str, value: &Value| match key {
                "maximum" => {
                    object.contains_key("enum")
                        || value
                            .as_u64()
                            .is_some_and(|most| most >= u64::from(u32::MAX))
                }
                "minItems" | "minLength" => value.as_u64() == Some(1),
                "required" => value.as_array().is_some_and(Vec::is_empty),
                "additionalProperties" => value.as_bool() == Some(false),
                _ => false,
            };
            object
                .iter()
                .filter(|(key, value)| !idle(key, value))
                .map(|(key, value)| {
                    let mut value = slim(value);
                    if limit_is_idle(key, &value) {
                        if let Some(text) = value.as_object_mut() {
                            text.remove("maxLength");
                        }
                    }
                    (key.clone(), value)
                })
                .collect::<Map<_, _>>()
                .into()
        }
        Value::Array(values) => values.iter().map(slim).collect(),
        other => other.clone(),
    }
}

fn group_tool(group: &Group, actions: &[(&'static str, &ToolSpec)]) -> WorkModelTool {
    let names: Vec<&str> = actions.iter().map(|(action, _)| *action).collect();
    let mut union = Map::new();
    union.insert(ACTION.to_owned(), json!({"type": "string", "enum": names}));
    for (_, spec) in actions {
        for (name, schema) in properties(spec) {
            if name == ACTION {
                continue;
            }
            match union.get(name) {
                Some(kept) if width(kept) >= width(schema) => {}
                _ => {
                    union.insert(name.clone(), schema.clone());
                }
            }
        }
    }
    WorkModelTool {
        name: group.name.to_owned(),
        description: format!(
            "{} Actions (? is optional): {}.",
            group.description,
            signatures(actions)
        ),
        schema: json!({
            "type": "object",
            // Not closed here: every inner tool refuses and names an unknown key.
            "properties": slim(&union.into()),
            "required": [ACTION],
        }),
        strict: false,
    }
}

/// The tools a model is given: one per group with at least one wanted row, in
/// the order of [`GROUPS`], then every tool without a row, unchanged and in the
/// order of `specs`. A tool with a row is only reachable through its group.
pub fn offered(
    rows: &[Row],
    specs: &[ToolSpec],
    wanted: impl Fn(&Group, &Row) -> bool,
) -> Vec<WorkModelTool> {
    let mut tools = Vec::new();
    for group in GROUPS {
        let actions: Vec<(&'static str, &ToolSpec)> = rows
            .iter()
            .filter(|row| row.group == group.name && wanted(group, row))
            .filter_map(|row| find_spec(specs, row.inner).map(|spec| (row.action, spec)))
            .collect();
        if !actions.is_empty() {
            tools.push(group_tool(group, &actions));
        }
    }
    tools.extend(
        specs
            .iter()
            .filter(|spec| !rows.iter().any(|row| row.inner == spec.def.name))
            .map(|spec| spec.def.clone()),
    );
    tools
}

/// Every `(group, property)` whose inner tools disagree on the property's
/// schema, or use the name `action` themselves. A test expects none.
pub fn conflicts(rows: &[Row], specs: &[ToolSpec]) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    for group in GROUPS {
        let mut seen: Vec<(&String, &Value)> = Vec::new();
        for spec in rows
            .iter()
            .filter(|row| row.group == group.name)
            .filter_map(|row| find_spec(specs, row.inner))
        {
            for (name, schema) in properties(spec) {
                let clash = name == ACTION
                    || seen
                        .iter()
                        .any(|(other, kept)| *other == name && differs(kept, schema));
                let entry = (group.name, name.clone());
                if clash && !found.contains(&entry) {
                    found.push(entry);
                }
                seen.push((name, schema));
            }
        }
    }
    found
}

/// A model's call, turned into the call of an inner tool.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolved {
    Call {
        name: String,
        args: Value,
    },
    /// A group was called without an action; these are allowed.
    NoAction(Vec<&'static str>),
    /// A group was called with an action it does not have; these are allowed.
    UnknownAction(Vec<&'static str>),
}

/// Turns a call of a group into the call of its inner tool. Any other name
/// stays as it is. Pass only the rows the caller may use. A group that shares
/// its name with one of its own inner tools, called without an action, is that
/// tool's call, so a caller of the single tool still works.
pub fn resolve(rows: &[Row], name: &str, mut args: Value) -> Resolved {
    if !GROUPS.iter().any(|group| group.name == name) {
        return Resolved::Call {
            name: name.to_owned(),
            args,
        };
    }
    let own = || rows.iter().filter(|row| row.group == name);
    let allowed = || own().map(|row| row.action).collect::<Vec<_>>();
    let action = match args
        .as_object_mut()
        .and_then(|object| object.remove(ACTION))
    {
        None | Some(Value::Null) if own().any(|row| row.inner == name) => {
            return Resolved::Call {
                name: name.to_owned(),
                args,
            }
        }
        None | Some(Value::Null) => return Resolved::NoAction(allowed()),
        Some(action) => action,
    };
    match own().find(|row| action.as_str() == Some(row.action)) {
        Some(row) => Resolved::Call {
            name: row.inner.to_owned(),
            args,
        },
        None => Resolved::UnknownAction(allowed()),
    }
}

/// Reading and reading private data are one kind: look.
fn kind(risk: Risk) -> Risk {
    match risk {
        Risk::ReadPrivate => Risk::Read,
        other => other,
    }
}

/// Every group has one kind (look, change, always asks, goes out). The error
/// names the groups that mix kinds or are not in [`GROUPS`].
pub fn kinds_ok(rows: &[Row], specs: &[ToolSpec]) -> Result<(), Vec<&'static str>> {
    let mut bad = Vec::new();
    let mut kinds: Vec<(&str, Risk)> = Vec::new();
    for row in rows {
        let known = GROUPS.iter().any(|group| group.name == row.group);
        let found = find_spec(specs, row.inner).map(|spec| kind(spec.risk));
        let mixed = found.is_some_and(|found| {
            kinds
                .iter()
                .any(|(group, other)| *group == row.group && *other != found)
        });
        if (!known || mixed) && !bad.contains(&row.group) {
            bad.push(row.group);
        }
        if let Some(found) = found {
            kinds.push((row.group, found));
        }
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(bad)
    }
}

#[cfg(test)]
mod tests {
    use super::super::app_tools::Source;
    use super::*;

    fn spec(name: &str, properties: Value, required: &[&str], risk: Risk) -> ToolSpec {
        ToolSpec {
            def: WorkModelTool {
                name: name.to_owned(),
                description: name.to_owned(),
                schema: json!({
                    "type": "object",
                    "properties": properties,
                    "required": required,
                    "additionalProperties": false,
                }),
                strict: false,
            },
            source: Source::Mail,
            risk,
        }
    }

    fn row(group: &'static str, action: &'static str, inner: &'static str) -> Row {
        Row {
            group,
            action,
            inner,
            outside: true,
        }
    }

    fn specs() -> Vec<ToolSpec> {
        let uid = json!({"type": "integer"});
        vec![
            spec("read_page", json!({}), &[], Risk::Read),
            spec(
                "mail_copy",
                json!({"uid": uid, "to": {"type": "string", "maxLength": 10}}),
                &["uid", "to"],
                Risk::Change,
            ),
            spec(
                "mail_flag",
                json!({"uid": uid, "to": {"type": "string", "maxLength": 90}}),
                &["uid"],
                Risk::Change,
            ),
            spec(
                "mail_read",
                json!({"uid": uid}),
                &["uid"],
                Risk::ReadPrivate,
            ),
        ]
    }

    const ROWS: &[Row] = &[
        Row {
            group: "mail_sort",
            action: "copy",
            inner: "mail_copy",
            outside: true,
        },
        Row {
            group: "mail_sort",
            action: "flag",
            inner: "mail_flag",
            outside: false,
        },
        Row {
            group: "mail_find",
            action: "read",
            inner: "mail_read",
            outside: true,
        },
    ];

    #[test]
    fn offered_groups_tools_in_a_fixed_order_and_passes_the_rest_on() {
        let tools = offered(ROWS, &specs(), |_, _| true);
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["mail_find", "mail_sort", "read_page"]);
        let sort = &tools[1];
        assert_eq!(sort.schema["required"], json!(["action"]));
        assert_eq!(
            sort.schema["properties"]["action"]["enum"],
            json!(["copy", "flag"])
        );
        assert_eq!(sort.schema["properties"]["to"]["maxLength"], 90);
        assert!(sort.schema["properties"]["uid"].is_object());
        assert!(sort.description.contains("copy(uid, to)"));
        assert!(sort.description.contains("flag(uid, to?)"));
    }

    #[test]
    fn offered_hides_unwanted_rows_and_empty_groups() {
        let tools = offered(ROWS, &specs(), |group, row| {
            group.name == "mail_sort" && row.outside
        });
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["mail_sort", "read_page"]);
        assert_eq!(
            tools[0].schema["properties"]["action"]["enum"],
            json!(["copy"])
        );
    }

    #[test]
    fn actions_with_the_same_arguments_share_one_entry() {
        let specs = specs();
        let actions = [
            ("copy", &specs[1]),
            ("flag", &specs[2]),
            ("move", &specs[1]),
            ("page", &specs[0]),
        ];
        assert_eq!(
            signatures(&actions),
            "copy, move(uid, to); flag(uid, to?); page()"
        );
    }

    #[test]
    fn a_group_leaves_out_only_bounds_that_say_nothing() {
        let schema = json!({
            "uid": {"type": "integer", "minimum": 1, "maximum": u32::MAX},
            "minutes": {"type": "integer", "enum": [0, 5], "maximum": 60},
            "limit": {"type": "integer", "maximum": 50},
            "refs": {"type": "array", "maxItems": 50, "items": {"maximum": i64::MAX}},
        });
        assert_eq!(
            slim(&schema),
            json!({
                "uid": {"type": "integer", "minimum": 1},
                "minutes": {"type": "integer", "enum": [0, 5]},
                "limit": {"type": "integer", "maximum": 50},
                "refs": {"type": "array", "maxItems": 50, "items": {}},
            })
        );
    }

    #[test]
    fn a_group_leaves_out_what_a_model_copies_or_already_knows() {
        let schema = json!({
            "folder": {"type": "string", "maxLength": 256},
            "query": {"type": "string", "minLength": 1, "maxLength": 200, "description": "Words"},
            "from": {"type": "string", "maxLength": 10, "description": "YYYY-MM-DD"},
            "to": {"type": "array", "minItems": 2, "maxItems": 20},
            "match": {
                "type": "object",
                "properties": {"account": {"type": "string", "maxLength": 64}},
                "required": [],
                "additionalProperties": false
            },
            "refs": {
                "type": "array",
                "minItems": 1,
                "maxItems": 50,
                "items": {"type": "object", "required": ["uids"], "additionalProperties": false}
            },
        });
        assert_eq!(
            slim(&schema),
            json!({
                "folder": {"type": "string"},
                "query": {"type": "string", "maxLength": 200, "description": "Words"},
                "from": {"type": "string", "description": "YYYY-MM-DD"},
                "to": {"type": "array", "minItems": 2, "maxItems": 20},
                "match": {
                    "type": "object",
                    "properties": {"account": {"type": "string"}}
                },
                "refs": {
                    "type": "array",
                    "maxItems": 50,
                    "items": {"type": "object", "required": ["uids"]}
                },
            })
        );
    }

    #[test]
    fn conflicts_reports_differing_schemas() {
        assert_eq!(conflicts(ROWS, &specs()), [("mail_sort", "to".to_owned())]);
        let own = [spec("x", json!({"action": {}}), &[], Risk::Change)];
        assert_eq!(
            conflicts(&[row("mail_sort", "x", "x")], &own),
            [("mail_sort", "action".to_owned())]
        );
    }

    #[test]
    fn resolve_turns_a_group_call_into_the_inner_call() {
        assert_eq!(
            resolve(ROWS, "mail_sort", json!({"action": "copy", "uid": 1})),
            Resolved::Call {
                name: "mail_copy".into(),
                args: json!({"uid": 1}),
            }
        );
        assert_eq!(
            resolve(ROWS, "read_page", json!({"action": "copy"})),
            Resolved::Call {
                name: "read_page".into(),
                args: json!({"action": "copy"}),
            }
        );
        let allowed = vec!["copy", "flag"];
        for args in [json!({}), json!({"action": null}), json!("copy")] {
            assert_eq!(
                resolve(ROWS, "mail_sort", args),
                Resolved::NoAction(allowed.clone())
            );
        }
        for args in [json!({"action": "read"}), json!({"action": 1})] {
            assert_eq!(
                resolve(ROWS, "mail_sort", args),
                Resolved::UnknownAction(allowed.clone())
            );
        }
    }

    #[test]
    fn resolve_keeps_the_single_tool_that_shares_its_group_name() {
        let rows = [row("mail_send", "send", "mail_send")];
        assert_eq!(
            resolve(&rows, "mail_send", json!({"to": "a"})),
            Resolved::Call {
                name: "mail_send".into(),
                args: json!({"to": "a"}),
            }
        );
        assert_eq!(
            resolve(&rows, "mail_send", json!({"action": "other"})),
            Resolved::UnknownAction(vec!["send"])
        );
    }

    #[test]
    fn kinds_ok_refuses_mixed_kinds_and_unknown_groups() {
        assert_eq!(kinds_ok(ROWS, &specs()), Ok(()));
        let looks = [
            row("mail_find", "read", "mail_read"),
            row("mail_find", "page", "read_page"),
        ];
        assert_eq!(kinds_ok(&looks, &specs()), Ok(()));
        let mixed = [
            row("mail_sort", "copy", "mail_copy"),
            row("mail_sort", "read", "mail_read"),
            row("nothing", "read", "mail_read"),
        ];
        assert_eq!(
            kinds_ok(&mixed, &specs()),
            Err(vec!["mail_sort", "nothing"])
        );
    }
}
