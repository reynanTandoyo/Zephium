//! Contract tests for every Ask Zephium tool adapter. The specs and the pure
//! checks are read directly, so no app is needed. Every tool schema is closed
//! and bounded, its name and description are well formed, and every check
//! refuses a call with an unknown key, no arguments, a null, or required keys
//! left empty. A new tool that breaks one of these rules fails here.

use std::collections::HashSet;

use serde_json::{json, Map, Value};
use zephium_calendar::jiff::tz::TimeZone;
use zephium_core::ids::ProfileId;
use zephium_core::mcp_server::{McpApp, McpAppKind, McpPast, McpRight};
use zephium_core::work::model::WorkModelTool;
use zephium_mcp::server::policy::Area;
use zephium_work_composition::page_assist::agent::{more_tools_definition, unloaded};
use zephium_work_composition::page_assist::app_groups::{self, kinds_ok, GROUPS};
use zephium_work_composition::page_assist::app_tools::{AppTools as _, Risk, ToolSpec};
use zephium_work_composition::page_assist::permission::{self, Ask, Inputs, Mode, Verdict};
use zephium_work_composition::page_assist::tools::definitions as page_tool_definitions;

use super::{
    app_views, browser, calendar_files, calendar_guests, calendar_more, calendar_read,
    calendar_series, calendar_write, data, downloads, mail_drafts, mail_files, mail_folders,
    mail_later, mail_more, mail_org, mail_people, mail_read, mail_rules, mail_send, notes,
    page_tools, pdf, sandbox, saved, settings, spaces, tabs, tasks,
};

use crate::mcp_server::handler::calls;
use crate::mcp_server::tools::{
    browse as mcp_browse, browse_act as mcp_browse_act, calendar as mcp_calendar,
    invitation as mcp_invitation, mail as mcp_mail, mail_write as mcp_write,
};

/// A pure check of a call: whether the tool accepts these arguments.
type Admitted = Box<dyn Fn(&str, &Value) -> bool>;

/// One adapter: the specs it offers, and its pure check of a call. The gates
/// are passed as open (not private, switched on), so only the arguments count.
struct Adapter {
    specs: Vec<ToolSpec>,
    admitted: Admitted,
}

impl Adapter {
    fn admits(&self, tool: &str, args: &Value) -> bool {
        (self.admitted)(tool, args)
    }
}

/// Every adapter of `assist_tools`, collected in one list.
fn adapters() -> Vec<Adapter> {
    vec![
        Adapter {
            specs: browser::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| browser::check(tool, args, &[]).is_ok()),
        },
        Adapter {
            specs: calendar_guests::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| {
                calendar_guests::check(tool, args, &TimeZone::UTC).is_ok()
            }),
        },
        Adapter {
            specs: calendar_read::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| calendar_read::check(tool, args).is_ok()),
        },
        Adapter {
            specs: calendar_write::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| {
                calendar_write::check(tool, args, &TimeZone::UTC).is_ok()
            }),
        },
        Adapter {
            specs: data::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| data::check(tool, args).is_ok()),
        },
        Adapter {
            specs: mail_org::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| {
                mail_org::check(false, true, tool, args).is_ok()
            }),
        },
        Adapter {
            specs: mail_read::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| {
                mail_read::check(false, true, tool, args).is_ok()
            }),
        },
        Adapter {
            specs: mail_send::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| {
                mail_send::check(false, true, tool, args).is_ok()
            }),
        },
        Adapter {
            specs: notes::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| notes::check(tool, args).is_ok()),
        },
        Adapter {
            specs: pdf::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| pdf::preview_of(tool, args, &[]).is_ok()),
        },
        Adapter {
            specs: settings::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| {
                if tool == "settings_read" {
                    settings::parse_read(args).is_ok()
                } else {
                    settings::parse_change(args).is_ok()
                }
            }),
        },
        Adapter {
            specs: tasks::tool_specs(),
            admitted: Box::new(|tool: &str, args: &Value| tasks::check(tool, args).is_ok()),
        },
        Adapter {
            specs: sandbox::SandboxTools::tool_specs(),
            admitted: Box::new(|_tool: &str, args: &Value| sandbox::parse(args).is_ok()),
        },
    ]
}

/// The specs of the adapters whose pure check is private to their own file;
/// that file's tests cover their refusals.
fn own_checked_specs() -> Vec<ToolSpec> {
    [
        app_views::tool_specs(),
        calendar_files::tool_specs(),
        calendar_more::tool_specs(),
        calendar_series::tool_specs(),
        downloads::tool_specs(),
        mail_drafts::tool_specs(),
        mail_files::tool_specs(),
        mail_folders::tool_specs(),
        mail_later::tool_specs(),
        mail_more::tool_specs(),
        mail_people::tool_specs(),
        mail_rules::tool_specs(),
        page_tools::tool_specs(),
        saved::tool_specs(),
        spaces::tool_specs(),
        tabs::tool_specs(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Whether `name` matches `^[a-z_]{3,40}$`.
fn well_formed_name(name: &str) -> bool {
    (3..=40).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
}

/// One schema node, checked where it sits: every object is closed and names
/// only its properties as required, every string has a length or an enum,
/// every array has a maximum count and every number a maximum. Nested objects
/// and array items are checked as well.
fn check_schema(tool: &str, path: &str, schema: &Value) {
    match schema.get("type").and_then(Value::as_str) {
        Some("object") => {
            assert_eq!(
                schema.get("additionalProperties"),
                Some(&json!(false)),
                "{tool} {path}: the object is open"
            );
            let properties = schema
                .get("properties")
                .and_then(Value::as_object)
                .expect("an object with properties");
            let required = schema
                .get("required")
                .and_then(Value::as_array)
                .expect("a list of required names");
            for key in required {
                let key = key.as_str().expect("a required name");
                assert!(
                    properties.contains_key(key),
                    "{tool} {path}: required {key} is not a property"
                );
            }
            for (key, property) in properties {
                check_schema(tool, &format!("{path}.{key}"), property);
            }
        }
        Some("string") => assert!(
            schema.get("maxLength").is_some() || schema.get("enum").is_some(),
            "{tool} {path}: a string with neither maxLength nor enum"
        ),
        Some("array") => {
            assert!(
                schema.get("maxItems").is_some(),
                "{tool} {path}: an array with no maxItems"
            );
            if let Some(items) = schema.get("items") {
                check_schema(tool, &format!("{path}[]"), items);
            }
        }
        Some("integer" | "number") => assert!(
            schema.get("maximum").is_some(),
            "{tool} {path}: a number with no maximum"
        ),
        _ => {}
    }
}

/// The names a tool requires, from its schema.
fn required_keys(spec: &ToolSpec) -> Vec<String> {
    spec.def.schema["required"]
        .as_array()
        .expect("a list of required names")
        .iter()
        .filter_map(|key| key.as_str().map(str::to_owned))
        .collect()
}

#[test]
fn every_tool_schema_is_closed_bounded_and_well_named() {
    let adapters = adapters();
    assert!(
        adapters.iter().all(|adapter| !adapter.specs.is_empty()),
        "an adapter offers no tool"
    );
    let own_checked = own_checked_specs();
    let specs = adapters
        .iter()
        .flat_map(|adapter| &adapter.specs)
        .chain(&own_checked);
    for spec in specs {
        let name = spec.def.name.as_str();
        assert!(
            well_formed_name(name),
            "{name}: a name must be 3 to 40 of a to z and underscore"
        );
        let length = spec.def.description.chars().count();
        assert!(
            (20..=400).contains(&length),
            "{name}: the description is {length} characters, not 20 to 400"
        );
        check_schema(name, "schema", &spec.def.schema);
    }
}

#[test]
fn every_check_refuses_an_open_or_empty_call() {
    for adapter in adapters() {
        for spec in &adapter.specs {
            let name = spec.def.name.as_str();
            assert!(
                !adapter.admits(name, &json!({"x": 1})),
                "{name} admits an unknown key"
            );
            let required = required_keys(spec);
            if required.is_empty() {
                // A tool with no required key may take no arguments at all.
                continue;
            }
            assert!(
                !adapter.admits(name, &json!({})),
                "{name} admits a call with no arguments"
            );
            assert!(!adapter.admits(name, &Value::Null), "{name} admits a null");
            let empty: Map<String, Value> =
                required.into_iter().map(|key| (key, json!(""))).collect();
            assert!(
                !adapter.admits(name, &Value::Object(empty)),
                "{name} admits required keys that are empty"
            );
        }
    }
}

/// Tools that stay single: no group takes them.
const UNGROUPED: &[&str] = &["pdf_list_open", "pdf_read", "run_sandbox_script"];

/// The specs of every tool a row may name: Ask's adapters and the ones written
/// for outside AI apps, each name once.
fn grouped_specs() -> Vec<ToolSpec> {
    let mut specs: Vec<ToolSpec> = adapters()
        .into_iter()
        .flat_map(|adapter| adapter.specs)
        .collect();
    specs.extend(own_checked_specs());
    let outside = [
        mcp_browse::McpBrowseTools.specs(),
        mcp_mail::tool_specs(),
        mcp_mail::label_specs(),
        mcp_calendar::tool_specs(),
        mcp_invitation::tool_specs(),
        mcp_write::tool_specs(),
    ];
    for spec in outside.into_iter().flatten() {
        if specs.iter().all(|known| known.def.name != spec.def.name) {
            specs.push(spec);
        }
    }
    specs
}

#[test]
fn every_row_and_every_tool_fit_together() {
    let specs = grouped_specs();
    let rows = super::rows();
    for row in rows {
        assert!(
            specs.iter().any(|spec| spec.def.name == row.inner),
            "{}: a row without a tool",
            row.inner
        );
        assert!(
            GROUPS.iter().any(|group| group.name == row.group),
            "{}: no such group",
            row.group
        );
        let same = rows
            .iter()
            .filter(|other| other.group == row.group && other.action == row.action)
            .count();
        assert_eq!(same, 1, "{} {}: an action twice", row.group, row.action);
    }
    for spec in &specs {
        let name = spec.def.name.as_str();
        let count = rows.iter().filter(|row| row.inner == name).count();
        let expected = usize::from(!UNGROUPED.contains(&name));
        assert_eq!(count, expected, "{name}: rows");
    }
    assert_eq!(kinds_ok(rows, &specs), Ok(()));
}

/// The most tokens the tools Ask Zephium starts with may take, page tools included.
const ASK_START_TOKENS: usize = 3_900;
/// The most tokens one outside connection (mail, calendar or browser) may offer.
const CONNECTION_TOKENS: usize = 2_500;
/// The most tools one outside connection may offer.
const CONNECTION_TOOLS: usize = 12;

/// Estimated tokens of one tool: the bytes of its name, description and schema,
/// divided by four.
fn tokens(name: &str, description: &str, schema: &str) -> usize {
    (name.len() + description.len() + schema.len()) / 4
}

/// The tools with their estimated tokens, largest first, for a failure text.
fn largest_first(sizes: &[(String, usize)]) -> String {
    let mut sorted: Vec<&(String, usize)> = sizes.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    sorted
        .iter()
        .map(|(name, size)| format!("{name} {size}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Keeps the first spec of each name, as the composite does.
fn first_of_each(specs: impl IntoIterator<Item = ToolSpec>) -> Vec<ToolSpec> {
    let mut kept: Vec<ToolSpec> = Vec::new();
    for spec in specs {
        if kept.iter().all(|known| known.def.name != spec.def.name) {
            kept.push(spec);
        }
    }
    kept
}

/// The specs Ask Zephium registers, in the order of `assist_tools::build`. The
/// app handle that `build` needs is not available to a test, so a family added
/// to `build` must be added here too; a family left out would make the budget
/// look smaller than it is.
fn ask_specs() -> Vec<ToolSpec> {
    first_of_each(
        [
            browser::tool_specs(),
            pdf::tool_specs(),
            mail_read::tool_specs(),
            mail_org::tool_specs(),
            mcp_write::tool_specs(),
            mail_send::tool_specs(),
            calendar_read::tool_specs(),
            calendar_write::tool_specs(),
            mcp_mail::tool_specs(),
            mcp_mail::label_specs(),
            mcp_calendar::tool_specs(),
            mcp_invitation::tool_specs(),
            notes::tool_specs(),
            tasks::tool_specs(),
            settings::tool_specs(),
            data::tool_specs(),
            mail_folders::tool_specs(),
            mail_more::tool_specs(),
            mail_later::tool_specs(),
            mail_drafts::tool_specs(),
            mail_files::tool_specs(),
            mail_people::tool_specs(),
            mail_rules::tool_specs(),
            calendar_more::tool_specs(),
            calendar_series::tool_specs(),
            calendar_guests::tool_specs(),
            calendar_files::tool_specs(),
            tabs::tool_specs(),
            spaces::tool_specs(),
            saved::tool_specs(),
            downloads::tool_specs(),
            page_tools::tool_specs(),
            app_views::tool_specs(),
            sandbox::SandboxTools::tool_specs(),
        ]
        .into_iter()
        .flatten(),
    )
}

/// The specs an outside connection can reach: the MCP-only browse adapters
/// first, then the Ask tools, as `catalog::tools` composes them.
fn outside_specs() -> Vec<ToolSpec> {
    let own = [
        mcp_browse::McpBrowseTools.specs(),
        mcp_browse_act::McpBrowseActTools.specs(),
    ];
    first_of_each(own.into_iter().flatten().chain(ask_specs()))
}

#[test]
fn every_row_names_a_tool_the_budget_counts() {
    let specs = outside_specs();
    for row in super::rows() {
        assert!(
            specs.iter().any(|spec| spec.def.name == row.inner),
            "{}: a row whose tool the budget does not count",
            row.inner
        );
    }
}

#[test]
fn ask_starts_within_its_token_budget() {
    // Starts without the on-demand groups, as `offered_tools` does, with the
    // `more_tools` line that offers the areas still to load.
    let specs = ask_specs();
    let mut tools: Vec<WorkModelTool> = page_tool_definitions();
    tools.extend(app_groups::offered(super::rows(), &specs, |group, _| {
        !group.on_demand
    }));
    let left = unloaded(super::rows(), &specs, &HashSet::new());
    tools.extend(more_tools_definition(&left));
    let sizes: Vec<(String, usize)> = tools
        .iter()
        .map(|tool| {
            let schema = tool.schema.to_string();
            let size = tokens(&tool.name, &tool.description, &schema);
            (tool.name.clone(), size)
        })
        .collect();
    let total: usize = sizes.iter().map(|(_, size)| size).sum();
    assert!(
        total <= ASK_START_TOKENS,
        "Ask starts with about {total} tokens, the limit is {ASK_START_TOKENS}. Largest first: {}",
        largest_first(&sizes)
    );
}

#[test]
fn each_outside_connection_fits_its_budget() {
    let specs = outside_specs();
    // Each connection asks for one area and has the right to change it, as the
    // handshake gives it; `only` keeps that area's tools alone.
    let connections = [
        (Area::Mail, "mail"),
        (Area::Calendar, "calendar"),
        (Area::Browse, "browser"),
    ];
    for (only, area) in connections {
        let app = McpApp {
            id: format!("budget-{area}"),
            profile: ProfileId::from(1),
            kind: McpAppKind::ClaudeCode,
            label: area.to_owned(),
            key_check: String::new(),
            mail: McpRight::Change,
            calendar: McpRight::Change,
            browse: McpRight::Change,
            past: McpPast::Ask,
            created_at: 0,
            last_used_at: None,
        };
        let tools = calls::offered(&app, &specs, Some(only));
        assert!(!tools.is_empty(), "{area}: the connection offers no tool");
        let sizes: Vec<(String, usize)> = tools
            .iter()
            .map(|tool| {
                let schema = serde_json::to_string(&*tool.input_schema).unwrap_or_default();
                let description = tool.description.as_deref().unwrap_or("");
                let size = tokens(&tool.name, description, &schema);
                (tool.name.to_string(), size)
            })
            .collect();
        let total: usize = sizes.iter().map(|(_, size)| size).sum();
        assert!(
            tools.len() <= CONNECTION_TOOLS,
            "{area}: {} tools, the limit is {CONNECTION_TOOLS}. Largest first: {}",
            tools.len(),
            largest_first(&sizes)
        );
        assert!(
            total <= CONNECTION_TOKENS,
            "{area}: about {total} tokens, the limit is {CONNECTION_TOKENS}. Largest first: {}",
            largest_first(&sizes)
        );
    }
}

/// Tools that always ask, whatever the chat allows (T-1347): every Destructive
/// and Outward tool. `mail_send` is listed too: it runs only when the send
/// setting is on (`permission::decide`).
const ALWAYS_ASKS: &[&str] = &[
    "bookmark_folder_delete",
    "calendar_cancel_meeting",
    "calendar_change_meeting",
    "calendar_delete",
    "calendar_invite",
    "calendar_respond",
    "mail_cancel_scheduled",
    "mail_delete",
    "mail_folder_delete",
    "mail_rule_add",
    "mail_rule_change",
    "mail_rule_delete",
    "mail_send",
    "mail_send_later",
    "space_delete",
];

/// Names with `delete` in them, and `bookmark_remove`, that stay Change because
/// the app can put them back (`page_assist/undo.rs`).
const UNDOABLE: &[&str] = &[
    "bookmark_remove",
    "mail_draft_delete",
    "note_delete",
    "task_delete",
];

/// The class a tool's name gives it (T-1347): a name with `delete`,
/// `remove_series` or `rule` (but the list `mail_rules`) is Destructive, and one with `send`, `respond`,
/// `invite` or `cancel_meeting` is Outward, except `cancel_scheduled`. `None`
/// when the name says nothing.
fn class_from_name(name: &str) -> Option<Risk> {
    let deletes = name.contains("delete")
        || name.contains("remove_series")
        || (name.contains("rule") && name != "mail_rules");
    if deletes && !UNDOABLE.contains(&name) {
        return Some(Risk::Destructive);
    }
    let sends = ["send", "respond", "invite", "cancel_meeting"]
        .iter()
        .any(|word| name.contains(*word));
    if sends && !name.contains("cancel_scheduled") {
        return Some(Risk::Outward);
    }
    None
}

/// A reading tool has `list`, `search` or `read` as a word of its name.
/// `mail_mark_read` marks mail as read, so it is a change and not a reading tool.
fn is_reading(name: &str) -> bool {
    // Changes of the reading list: `list` and `read` name the list here.
    if [
        "reading_list_add",
        "reading_list_read",
        "reading_list_remove",
    ]
    .contains(&name)
    {
        return false;
    }
    let words: Vec<&str> = name.split('_').collect();
    words.contains(&"list")
        || words.contains(&"search")
        || (words.contains(&"read") && !words.contains(&"mark"))
}

#[test]
fn a_name_that_says_delete_or_send_has_that_class() {
    let specs = outside_specs();
    for spec in &specs {
        let name = spec.def.name.as_str();
        if let Some(class) = class_from_name(name) {
            assert_eq!(spec.risk, class, "{name}: its name says {class:?}");
        }
    }
    for name in UNDOABLE {
        if let Some(spec) = specs.iter().find(|spec| spec.def.name == *name) {
            assert_eq!(
                spec.risk,
                Risk::Change,
                "{name} can be put back, so it is Change"
            );
        }
    }
}

#[test]
fn reading_tools_are_read_or_read_private() {
    for spec in outside_specs() {
        let name = spec.def.name.as_str();
        if is_reading(name) {
            assert!(
                matches!(spec.risk, Risk::Read | Risk::ReadPrivate),
                "{name}: a reading tool is {:?}",
                spec.risk
            );
        }
    }
}

#[test]
fn always_asks_is_exactly_the_destructive_and_outward_tools() {
    let specs = outside_specs();
    let mut seen = HashSet::new();
    for name in ALWAYS_ASKS {
        assert!(seen.insert(*name), "{name} is listed twice");
        assert!(
            specs.iter().any(|spec| spec.def.name == *name),
            "{name} is listed, but no tool has that name"
        );
    }
    for spec in &specs {
        let name = spec.def.name.as_str();
        let risky = matches!(spec.risk, Risk::Destructive | Risk::Outward);
        let listed = ALWAYS_ASKS.contains(&name);
        assert_eq!(
            risky,
            listed,
            "{name} is {:?}; it must{} be in ALWAYS_ASKS",
            spec.risk,
            if risky { "" } else { " not" }
        );
    }
}

#[test]
fn always_allow_still_asks_for_every_always_asks_tool() {
    let specs = outside_specs();
    for name in ALWAYS_ASKS {
        let spec = specs
            .iter()
            .find(|spec| spec.def.name == *name)
            .expect("a listed tool");
        // Every other input as loose as it gets: always allow, an untainted chat,
        // the source allowed, the Mail notice accepted and the send setting on.
        let send = *name == "mail_send";
        let inputs = Inputs {
            mode: Mode::AlwaysAllow,
            source: spec.source,
            risk: spec.risk,
            tainted: false,
            source_allowed: true,
            mail_notice_accepted: true,
            auto_send_email: true,
            is_mail_send: send,
            over_limit: false,
        };
        let expected = if send {
            Verdict::Run
        } else {
            Verdict::Ask(Ask::Action)
        };
        assert_eq!(
            permission::decide(&inputs),
            expected,
            "{name} with the loosest inputs"
        );
        if send {
            let setting_off = Inputs {
                auto_send_email: false,
                ..inputs
            };
            assert_eq!(
                permission::decide(&setting_off),
                Verdict::Ask(Ask::Action),
                "{name} with the send setting off"
            );
        }
    }
}

/// A group takes `action` to name the inner tool, so an inner argument of the
/// same name never reaches it.
#[test]
fn no_grouped_tool_has_an_argument_named_action() {
    let specs = grouped_specs();
    for row in super::rows() {
        let spec = specs
            .iter()
            .find(|spec| spec.def.name == row.inner)
            .expect("a row's tool");
        assert!(
            spec.def.schema["properties"].get("action").is_none(),
            "{}: an argument named action",
            row.inner
        );
    }
}

/// The open email (T-1611) takes no arguments: its schema declares no property,
/// and the mail adapter admits the empty call only.
#[test]
fn the_open_email_declares_no_arguments() {
    let open = mail_read::tool_specs()
        .into_iter()
        .find(|spec| spec.def.name == "mail_open_now")
        .expect("mail_open_now is declared");
    assert_eq!(open.def.schema["properties"], json!({}));
    assert!(required_keys(&open).is_empty());
    let adapter = adapters()
        .into_iter()
        .find(|adapter| {
            adapter
                .specs
                .iter()
                .any(|spec| spec.def.name == "mail_open_now")
        })
        .expect("the mail adapter offers it");
    assert!(adapter.admits("mail_open_now", &json!({})));
    assert!(!adapter.admits("mail_open_now", &json!({"uid": 1})));
}

#[test]
fn mail_search_admits_empty_and_account_alone_and_allows_up_to_100() {
    let search = mail_read::tool_specs()
        .into_iter()
        .find(|spec| spec.def.name == "mail_search")
        .expect("mail_search is declared");
    assert_eq!(
        search.source,
        zephium_work_composition::page_assist::app_tools::Source::Mail
    );
    assert_eq!(
        search.def.schema["properties"]["limit"]["maximum"],
        json!(100)
    );
    assert_eq!(
        search.def.schema["properties"]["preview"]["type"],
        json!("boolean")
    );
    assert!(
        search.def.description.contains("account|folder")
            && search
                .def
                .description
                .contains("mail_read needs account, folder and uid")
            && search
                .def
                .description
                .contains("preview true adds the beginning of each email when it is known"),
        "{}",
        search.def.description
    );
    assert!(required_keys(&search).is_empty());
    let adapter = adapters()
        .into_iter()
        .find(|adapter| {
            adapter
                .specs
                .iter()
                .any(|spec| spec.def.name == "mail_search")
        })
        .expect("the mail adapter offers it");
    assert!(adapter.admits("mail_search", &json!({})));
    assert!(adapter.admits("mail_search", &json!({"account": "m1"})));
    assert!(adapter.admits("mail_search", &json!({"preview": true})));
    assert!(adapter.admits("mail_search", &json!({"preview": false})));
    assert!(!adapter.admits("mail_search", &json!({"preview": "yes"})));
    assert!(adapter.admits("mail_search", &json!({"limit": 500})));
    assert!(!adapter.admits("mail_search", &json!({"limit": 0})));
    assert!(!adapter.admits("mail_search", &json!({"unknown": 1})));
}

#[test]
fn mail_refs_schemas_declare_only_the_short_uids_form_while_both_work() {
    let refs_tools: Vec<ToolSpec> = [
        mail_read::tool_specs(),
        mail_org::tool_specs(),
        mail_later::tool_specs(),
        mail_more::tool_specs(),
    ]
    .into_iter()
    .flatten()
    .filter(|spec| spec.def.schema["properties"].get("refs").is_some())
    .collect();
    assert_eq!(refs_tools.len(), 14);
    for spec in &refs_tools {
        let name = spec.def.name.as_str();
        let items = &spec.def.schema["properties"]["refs"]["items"];
        assert!(
            items["properties"].get("uids").is_some(),
            "{name}: missing uids"
        );
        assert!(
            items["properties"].get("uid").is_none(),
            "{name}: schema still shows old uid"
        );
        assert_eq!(
            items["required"],
            json!(["account", "folder", "uids"]),
            "{name}"
        );
    }
    let short = json!({"refs": [{"account": "m1", "folder": "INBOX", "uids": [1, 2]}]});
    let old = json!({"refs": [{"account": "m1", "folder": "INBOX", "uid": 1}]});
    assert!(mail_read::check(false, true, "mail_read", &short).is_ok());
    assert!(mail_read::check(false, true, "mail_read", &old).is_ok());
    assert!(mail_read::check(false, true, "mail_conversation", &short).is_ok());
    assert!(mail_read::check(false, true, "mail_conversation", &old).is_ok());
    assert!(mail_org::check(false, true, "mail_trash", &short).is_ok());
    assert!(mail_org::check(false, true, "mail_trash", &old).is_ok());
}

#[test]
fn a_mail_rule_can_be_added_and_changed_through_its_group() {
    let calls = [
        (
            "mail_rule_add",
            json!({"action": "rule_add", "account": "m1", "version": "v",
                "field": "from", "contains": "shop", "then": "flag"}),
        ),
        (
            "mail_rule_change",
            json!({"action": "rule_change", "account": "m1", "version": "v",
                "number": 1, "then": "mark_read"}),
        ),
    ];
    for (inner, mut args) in calls {
        let resolved = app_groups::resolve(super::rows(), "mail_delete", args.clone());
        args.as_object_mut().expect("object").remove("action");
        assert_eq!(
            resolved,
            app_groups::Resolved::Call {
                name: inner.to_owned(),
                args,
            }
        );
    }
}
