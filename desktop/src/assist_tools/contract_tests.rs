//! Contract tests for every Ask Zephium tool adapter. The specs and the pure
//! checks are read directly, so no app is needed. Every tool schema is closed
//! and bounded, its name and description are well formed, and every check
//! refuses a call with an unknown key, no arguments, a null, or required keys
//! left empty. A new tool that breaks one of these rules fails here.

use serde_json::{json, Map, Value};
use zephium_calendar::jiff::tz::TimeZone;
use zephium_work_composition::page_assist::app_groups::{kinds_ok, GROUPS};
use zephium_work_composition::page_assist::app_tools::ToolSpec;

use super::{
    browser, calendar_read, calendar_write, data, mail_org, mail_read, mail_send, notes, pdf,
    sandbox, settings, tasks,
};

use crate::mcp_server::tools::{
    calendar as mcp_calendar, invitation as mcp_invitation, mail as mcp_mail,
    mail_write as mcp_write,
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
    for adapter in &adapters {
        for spec in &adapter.specs {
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
    let outside = [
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
