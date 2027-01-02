//! The tools outside AI apps may call (T-1056). A tool is offered only if it
//! is one of [`entries`]: a row of [`CATALOG`], or a tool whose group row is
//! marked `outside` (T-1415). Any other name is refused as unknown, even when
//! the Ask tool layer has a tool of that name. A new tool needs only that
//! mark; MCP-only adapters (`tools/*`) are added to [`tools`].
//!
//! A row names the MCP tool, the Ask tool it runs on (`assist_tools`), the
//! area whose right it needs and its risk class. A row's risk is never lower
//! than the risk its Ask tool declares; if an Ask tool ever declares a higher
//! one, the higher of the two counts ([`risk`]).

use std::sync::{Arc, LazyLock};

use serde_json::Value;
use tauri::AppHandle;
use zephium_mcp::server::policy::{Area, Risk};
use zephium_mcp::server::rmcp::model::{Tool, ToolAnnotations};
use zephium_store::SqliteStore;
use zephium_work_composition::page_assist::app_groups::{self, GROUPS};
use zephium_work_composition::page_assist::app_tools::{self, AppTools, ToolSpec};

use crate::assist_tools::Composite;

use super::tools::{browse::McpBrowseTools, browse_act::McpBrowseActTools};

/// One tool the server offers.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    /// The name the outside app sees and calls.
    pub(super) name: &'static str,
    /// The tool of the Ask tool layer that does the work.
    pub(super) inner: &'static str,
    /// The area whose right the app needs.
    pub(super) area: Area,
    pub(super) risk: Risk,
}

/// The tools with a name or class of their own: stage 1 reads, stage 2 sorts mail and changes
/// the person's own events, stage 3 writes mail and answers invitations, stage 4
/// browses in the app's agent tab.
pub(super) const CATALOG: &[Entry] = &[
    // Tab titles and addresses are private, although the Ask spec says Read.
    Entry {
        name: "tabs_list",
        inner: "list_all_tabs",
        area: Area::Browse,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "mail_search",
        inner: "mail_search",
        area: Area::Mail,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "mail_read",
        inner: "mail_read",
        area: Area::Mail,
        risk: Risk::ReadPrivate,
    },
    // The email open in Mail, with no arguments (T-1611).
    Entry {
        name: "mail_open_now",
        inner: "mail_open_now",
        area: Area::Mail,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "calendar_list",
        inner: "calendar_list",
        area: Area::Calendar,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "calendar_free_slots",
        inner: "calendar_free_slots",
        area: Area::Calendar,
        risk: Risk::ReadPrivate,
    },
    // What the person did before: see [`is_past`].
    Entry {
        name: "history_search",
        inner: "history_search",
        area: Area::Browse,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "downloads_list",
        inner: "downloads_list",
        area: Area::Browse,
        risk: Risk::ReadPrivate,
    },
    // The MCP-only adapters of `tools/*`: the MCP name is the inner name.
    Entry {
        name: "mail_accounts",
        inner: "mail_accounts",
        area: Area::Mail,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "mail_folders",
        inner: "mail_folders",
        area: Area::Mail,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "mail_list",
        inner: "mail_list",
        area: Area::Mail,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "page_read",
        inner: "page_read",
        area: Area::Browse,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "calendar_calendars",
        inner: "calendar_calendars",
        area: Area::Calendar,
        risk: Risk::ReadPrivate,
    },
    // Sorting mail and changing events (T-1072).
    Entry {
        name: "mail_mark_read",
        inner: "mail_mark_read",
        area: Area::Mail,
        risk: Risk::Change,
    },
    Entry {
        name: "mail_flag",
        inner: "mail_flag",
        area: Area::Mail,
        risk: Risk::Change,
    },
    Entry {
        name: "mail_move",
        inner: "mail_move",
        area: Area::Mail,
        risk: Risk::Change,
    },
    Entry {
        name: "mail_archive",
        inner: "mail_archive",
        area: Area::Mail,
        risk: Risk::Change,
    },
    Entry {
        name: "mail_trash",
        inner: "mail_trash",
        area: Area::Mail,
        risk: Risk::Change,
    },
    // Deleting for good: always asks.
    Entry {
        name: "mail_delete",
        inner: "mail_delete",
        area: Area::Mail,
        risk: Risk::Destructive,
    },
    Entry {
        name: "mail_label",
        inner: "mail_label",
        area: Area::Mail,
        risk: Risk::Change,
    },
    Entry {
        name: "calendar_create",
        inner: "calendar_create",
        area: Area::Calendar,
        risk: Risk::Change,
    },
    Entry {
        name: "calendar_update",
        inner: "calendar_update",
        area: Area::Calendar,
        risk: Risk::Change,
    },
    Entry {
        name: "calendar_delete",
        inner: "calendar_delete",
        area: Area::Calendar,
        risk: Risk::Destructive,
    },
    // Writing mail (T-1083).
    Entry {
        name: "mail_draft",
        inner: "mail_draft",
        area: Area::Mail,
        risk: Risk::Change,
    },
    Entry {
        name: "mail_reply",
        inner: "mail_reply",
        area: Area::Mail,
        risk: Risk::Change,
    },
    Entry {
        name: "mail_forward",
        inner: "mail_forward",
        area: Area::Mail,
        risk: Risk::Change,
    },
    Entry {
        name: "mail_send",
        inner: "mail_send",
        area: Area::Mail,
        risk: Risk::Outward,
    },
    // The id of an email's invitation, for `calendar_respond` (T-1173).
    Entry {
        name: "mail_invitation",
        inner: "mail_invitation",
        area: Area::Mail,
        risk: Risk::ReadPrivate,
    },
    // Answering invitations (T-1084): the reply leaves the computer.
    Entry {
        name: "calendar_respond",
        inner: "calendar_respond",
        area: Area::Calendar,
        risk: Risk::Outward,
    },
    // Browsing in the app's own agent tab (T-1090).
    Entry {
        name: "browse_open",
        inner: "browse_open",
        area: Area::Browse,
        risk: Risk::Change,
    },
    Entry {
        name: "browse_read",
        inner: "browse_read",
        area: Area::Browse,
        risk: Risk::ReadPrivate,
    },
    Entry {
        name: "browse_scroll",
        inner: "browse_scroll",
        area: Area::Browse,
        risk: Risk::Read,
    },
    Entry {
        name: "browse_click",
        inner: "browse_click",
        area: Area::Browse,
        risk: Risk::Change,
    },
    Entry {
        name: "browse_type",
        inner: "browse_type",
        area: Area::Browse,
        risk: Risk::Change,
    },
    Entry {
        name: "browse_select",
        inner: "browse_select",
        area: Area::Browse,
        risk: Risk::Change,
    },
];

/// The tools that show what the person did before (history, downloads, closed
/// tabs). Beside the right of their area they need the app's history and
/// downloads permission.
const PAST: &[&str] = &["history_search", "downloads_list", "tabs_closed"];

/// Whether `entry` needs the history and downloads permission.
pub(super) fn is_past(entry: &Entry) -> bool {
    PAST.contains(&entry.inner)
}

/// Everything the server offers: [`CATALOG`], then one entry for every other
/// tool whose group row is marked `outside`.
pub(super) fn entries() -> &'static [Entry] {
    static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
        let mut entries = CATALOG.to_vec();
        for row in crate::assist_tools::rows().iter().filter(|row| row.outside) {
            if entries.iter().any(|entry| entry.inner == row.inner) {
                continue;
            }
            let Some(area) = GROUPS
                .iter()
                .find(|group| group.name == row.group)
                .and_then(|group| area_of_group(group.area))
            else {
                continue;
            };
            entries.push(Entry {
                name: row.inner,
                inner: row.inner,
                area,
                // The lowest class, so [`risk`] counts the one of the spec.
                risk: Risk::Read,
            });
        }
        entries
    });
    &ENTRIES
}

/// The right a group's tools need; personal tools are never offered.
fn area_of_group(area: app_groups::Area) -> Option<Area> {
    match area {
        app_groups::Area::Mail => Some(Area::Mail),
        app_groups::Area::Calendar => Some(Area::Calendar),
        app_groups::Area::Browser => Some(Area::Browse),
        app_groups::Area::Personal => None,
    }
}

/// The entry of the MCP tool `name`, if the server offers it.
pub(super) fn entry(name: &str) -> Option<&'static Entry> {
    entries().iter().find(|entry| entry.name == name)
}

/// The row that runs on the Ask tool `inner`: the way from a group's action.
pub(super) fn entry_for_inner(inner: &str) -> Option<&'static Entry> {
    entries().iter().find(|entry| entry.inner == inner)
}

/// The tools the rows run on, built once at startup. The mail list, the label,
/// the calendar list and the invitation reader are Ask tools too (T-1317), and
/// so are the mail writing tools (T-1336), so `build` brings them.
pub(super) fn tools(app: &AppHandle, store: Arc<SqliteStore>) -> Composite {
    let own: Vec<Arc<dyn AppTools>> = vec![Arc::new(McpBrowseTools), Arc::new(McpBrowseActTools)];
    compose(own, Arc::new(crate::assist_tools::build(app, store)))
}

/// The MCP-only adapters of `tools/*` (the browse tools), then the Ask tools. A
/// name both offer belongs to the one that comes first.
fn compose(mut own: Vec<Arc<dyn AppTools>>, ask: Arc<dyn AppTools>) -> Composite {
    own.push(ask);
    Composite::new(own)
}

/// The spec of the tool `entry` runs on, if `specs` has it.
pub(super) fn inner_spec<'a>(entry: &Entry, specs: &'a [ToolSpec]) -> Option<&'a ToolSpec> {
    specs.iter().find(|spec| spec.def.name == entry.inner)
}

/// The access-rule class of an Ask risk class.
pub(super) fn risk_of(risk: app_tools::Risk) -> Risk {
    match risk {
        app_tools::Risk::Read => Risk::Read,
        app_tools::Risk::ReadPrivate => Risk::ReadPrivate,
        app_tools::Risk::Change => Risk::Change,
        app_tools::Risk::Destructive => Risk::Destructive,
        app_tools::Risk::Outward => Risk::Outward,
    }
}

/// Orders the classes from harmless to most far-reaching.
pub(super) fn rank(risk: Risk) -> u8 {
    match risk {
        Risk::Read => 0,
        Risk::ReadPrivate => 1,
        Risk::Change => 2,
        Risk::Destructive => 3,
        Risk::Outward => 4,
    }
}

/// The class a call of `entry` counts with: the row's, or its Ask tool's
/// when that one is higher.
pub(super) fn risk(entry: &Entry, spec: &ToolSpec) -> Risk {
    let inner = risk_of(spec.risk);
    if rank(inner) > rank(entry.risk) {
        inner
    } else {
        entry.risk
    }
}

/// The hints an app sees for a class. Zephium never relies on them: the
/// access rules decide every call.
pub(super) fn annotations(risk: Risk) -> ToolAnnotations {
    ToolAnnotations::new()
        .read_only(matches!(risk, Risk::Read | Risk::ReadPrivate))
        .destructive(risk == Risk::Destructive)
        .open_world(risk == Risk::Outward)
}

/// The MCP tool of `entry`: the Ask tool's schema and description under the
/// row's name, with the hints of its class. `None`, with one diagnostics
/// line, when the Ask tool is missing or its schema is not an object.
pub(super) fn spec_for(entry: &Entry, specs: &[ToolSpec]) -> Option<Tool> {
    let Some(spec) = inner_spec(entry, specs) else {
        crate::write_diagnostic(format_args!("mcp: catalog missing tool={}", entry.name));
        return None;
    };
    let Value::Object(schema) = &spec.def.schema else {
        crate::write_diagnostic(format_args!("mcp: catalog bad_schema tool={}", entry.name));
        return None;
    };
    let tool = Tool::new(entry.name, spec.def.description.clone(), schema.clone())
        .with_annotations(annotations(risk(entry, spec)));
    Some(tool)
}

#[cfg(test)]
mod tests {
    use super::super::tools::mail::McpMailTools;
    use super::super::tools::mail_write::McpMailWriteTools;
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;
    use zephium_core::work::model::WorkModelTool;
    use zephium_work_composition::page_assist::app_tools::{
        Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    };
    use zephium_work_composition::page_assist::port::BoxFuture;

    /// The Ask tools and the MCP-only tools the rows run on.
    const INNER: &[&str] = &[
        "list_all_tabs",
        "mail_search",
        "mail_read",
        "mail_open_now",
        "calendar_list",
        "calendar_free_slots",
        "history_search",
        "downloads_list",
        "mail_accounts",
        "mail_folders",
        "mail_list",
        "page_read",
        "calendar_calendars",
        "mail_mark_read",
        "mail_flag",
        "mail_move",
        "mail_archive",
        "mail_trash",
        "mail_delete",
        "mail_label",
        "calendar_create",
        "calendar_update",
        "calendar_delete",
        "mail_draft",
        "mail_reply",
        "mail_forward",
        "mail_send",
        "mail_invitation",
        "calendar_respond",
        "browse_open",
        "browse_read",
        "browse_scroll",
        "browse_click",
        "browse_type",
        "browse_select",
    ];

    /// The adapter files that declare those tools, read as source: building
    /// the real browse and calendar adapters needs a running app. The mail
    /// adapters' specs need none, so `declared_anywhere` asks for those.
    const SOURCES: &[&str] = &[
        include_str!("../assist_tools/browser.rs"),
        include_str!("../assist_tools/mail_read.rs"),
        include_str!("../assist_tools/calendar_read.rs"),
        include_str!("../assist_tools/mail_org.rs"),
        include_str!("../assist_tools/calendar_write.rs"),
        include_str!("../assist_tools/data.rs"),
        include_str!("tools/browse.rs"),
        include_str!("tools/calendar.rs"),
        include_str!("tools/invitation.rs"),
    ];

    /// The risk class an adapter file declares for the tool `name`: the
    /// `const X: &str = "name";` line, then the first `Risk::` after `spec(X,`
    /// (an Ask adapter) or after `name: X.` (an MCP-only spec literal) in the
    /// code above the tests.
    fn declared(source: &str, name: &str) -> Option<Risk> {
        let code = source.split("#[cfg(test)]").next()?;
        let value = format!("\"{name}\";");
        let constant = code.lines().find_map(|line| {
            let rest = line.trim().strip_prefix("const ")?;
            let (ident, literal) = rest.split_once(": &str = ")?;
            (literal == value).then_some(ident)
        })?;
        let call = format!("{constant},");
        let field = format!("name: {constant}.");
        let at = code
            .match_indices("spec(")
            .map(|(at, _)| at + "spec(".len())
            .find(|at| code[*at..].trim_start().starts_with(&call))
            .or_else(|| code.find(&field).map(|at| at + field.len()))?;
        let rest = &code[at..];
        let risk = rest[rest.find("Risk::")? + "Risk::".len()..]
            .split(|c: char| !c.is_ascii_alphanumeric())
            .next()?;
        match risk {
            "Read" => Some(Risk::Read),
            "ReadPrivate" => Some(Risk::ReadPrivate),
            "Change" => Some(Risk::Change),
            "Destructive" => Some(Risk::Destructive),
            "Outward" => Some(Risk::Outward),
            _ => None,
        }
    }

    /// The risk the adapters declare for `name`: the first source file that
    /// declares it, else the specs of the adapters that need no app.
    fn declared_anywhere(name: &str) -> Option<Risk> {
        SOURCES
            .iter()
            .find_map(|source| declared(source, name))
            .or_else(|| {
                McpMailTools
                    .specs()
                    .into_iter()
                    .chain(super::super::tools::mail::label_specs())
                    .chain(McpMailWriteTools.specs())
                    .chain(McpBrowseActTools.specs())
                    .find(|tool| tool.def.name == name)
                    .map(|tool| risk_of(tool.risk))
            })
    }

    fn spec(name: &str, risk: app_tools::Risk, schema: Value) -> ToolSpec {
        ToolSpec {
            def: WorkModelTool {
                name: name.to_owned(),
                description: format!("{name} description"),
                schema,
                strict: false,
            },
            source: Source::Mail,
            risk,
        }
    }

    #[test]
    fn names_are_unique_and_well_formed() {
        let mut seen = HashSet::new();
        for row in CATALOG {
            let name = row.name;
            assert!((3..=40).contains(&name.len()), "{name}");
            assert!(
                name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "{name}"
            );
            assert!(seen.insert(name), "{name} is offered twice");
            assert_eq!(entry(name).map(|e| e.inner), Some(row.inner));
        }
    }

    #[test]
    fn every_row_runs_on_a_tool_an_adapter_declares() {
        let inner: Vec<&str> = CATALOG.iter().map(|entry| entry.inner).collect();
        assert_eq!(inner, INNER);
        for name in INNER {
            assert!(
                declared_anywhere(name).is_some(),
                "no adapter declares {name}"
            );
        }
        assert_eq!(declared_anywhere("list_all_tabs"), Some(Risk::Read));
        assert_eq!(declared_anywhere("close_tab"), Some(Risk::Change));
        assert_eq!(declared_anywhere("no_such_tool"), None);
    }

    #[test]
    fn no_row_is_less_risky_than_its_ask_tool() {
        for row in CATALOG {
            let inner = declared_anywhere(row.inner).expect("declared");
            assert!(
                rank(row.risk) >= rank(inner),
                "{} is {:?} but {} is {:?}",
                row.name,
                row.risk,
                row.inner,
                inner
            );
        }
        let tabs = entry("tabs_list").expect("row");
        assert_eq!(tabs.risk, Risk::ReadPrivate, "tab titles are private");
    }

    #[test]
    fn every_tool_marked_outside_has_an_entry_and_no_other() {
        let rows = crate::assist_tools::rows();
        for row in rows.iter().filter(|row| row.outside) {
            assert!(entry_for_inner(row.inner).is_some(), "{}", row.inner);
        }
        for row in rows.iter().filter(|row| !row.outside) {
            assert!(
                entry_for_inner(row.inner).is_none()
                    || CATALOG.iter().any(|entry| entry.inner == row.inner),
                "{}",
                row.inner
            );
        }
        for name in ["focus_tab", "close_tab", "bookmark_remove"] {
            assert_eq!(entry(name).map(|e| e.area), Some(Area::Browse), "{name}");
        }
        for name in ["history_search", "downloads_list", "tabs_closed"] {
            let row = entry(name).expect("row");
            assert!(is_past(row), "{name}");
            assert_eq!(row.area, Area::Browse, "{name}");
        }
        assert!(entries()
            .iter()
            .filter(|entry| is_past(entry))
            .all(|entry| PAST.contains(&entry.name)));
        for name in [
            "download_pause",
            "download_resume",
            "download_cancel",
            "download_show",
        ] {
            assert!(entry(name).is_none(), "{name}");
        }
        let mut seen = HashSet::new();
        assert!(entries().iter().all(|entry| seen.insert(entry.name)));
    }

    #[test]
    fn the_open_email_needs_the_mail_right_like_mail_read() {
        // Same area and class as `mail_read`, so the same right and the same
        // private-window and Mail-switch refusals apply (`policy::visible`).
        let open = entry("mail_open_now").expect("row");
        let read = entry("mail_read").expect("row");
        assert_eq!((open.area, open.risk), (read.area, read.risk));
        assert_eq!((open.area, open.risk), (Area::Mail, Risk::ReadPrivate));
    }

    #[test]
    fn answering_invitations_is_outward() {
        let row = entry("calendar_respond").expect("row");
        assert_eq!(
            (row.inner, row.area, row.risk),
            ("calendar_respond", Area::Calendar, Risk::Outward)
        );
    }

    #[test]
    fn drafts_change_and_only_sending_is_outward() {
        for (name, risk) in [
            ("mail_draft", Risk::Change),
            ("mail_reply", Risk::Change),
            ("mail_forward", Risk::Change),
            ("mail_send", Risk::Outward),
        ] {
            let row = entry(name).expect("row");
            assert_eq!((row.area, row.risk), (Area::Mail, risk), "{name}");
        }
    }

    #[test]
    fn the_higher_risk_counts() {
        let row = entry("mail_read").expect("row");
        let lower = spec("mail_read", app_tools::Risk::Read, json!({}));
        assert_eq!(risk(row, &lower), Risk::ReadPrivate);
        let higher = spec("mail_read", app_tools::Risk::Outward, json!({}));
        assert_eq!(risk(row, &higher), Risk::Outward);
        let ranks: Vec<u8> = [
            Risk::Read,
            Risk::ReadPrivate,
            Risk::Change,
            Risk::Destructive,
            Risk::Outward,
        ]
        .into_iter()
        .map(rank)
        .collect();
        assert_eq!(ranks, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn annotations_follow_the_class() {
        let read = annotations(Risk::ReadPrivate);
        assert_eq!(read.read_only_hint, Some(true));
        assert_eq!(read.destructive_hint, Some(false));
        assert_eq!(read.open_world_hint, Some(false));
        let destructive = annotations(Risk::Destructive);
        assert_eq!(destructive.read_only_hint, Some(false));
        assert_eq!(destructive.destructive_hint, Some(true));
        let outward = annotations(Risk::Outward);
        assert_eq!(outward.read_only_hint, Some(false));
        assert_eq!(outward.open_world_hint, Some(true));
        let change = annotations(Risk::Change);
        assert_eq!(change.read_only_hint, Some(false));
        assert_eq!(change.destructive_hint, Some(false));
        assert_eq!(change.open_world_hint, Some(false));
    }

    #[test]
    fn spec_for_renames_the_ask_tool_and_skips_a_missing_one() {
        let schema = json!({"type": "object", "properties": {}, "additionalProperties": false});
        let specs = vec![spec("list_all_tabs", app_tools::Risk::Read, schema.clone())];
        let row = entry("tabs_list").expect("row");
        let tool = spec_for(row, &specs).expect("tool");
        assert_eq!(tool.name, "tabs_list");
        assert_eq!(
            tool.description.as_deref(),
            Some("list_all_tabs description")
        );
        assert_eq!(Value::Object((*tool.input_schema).clone()), schema);
        let hints = tool.annotations.expect("hints");
        assert_eq!(hints.read_only_hint, Some(true));
        assert!(spec_for(entry("mail_read").expect("row"), &specs).is_none());
        let bad = vec![spec("list_all_tabs", app_tools::Risk::Read, json!("x"))];
        assert!(spec_for(row, &bad).is_none());
    }

    /// Offers fixed specs and runs nothing.
    struct Fixed(Vec<ToolSpec>);

    impl AppTools for Fixed {
        fn specs(&self) -> Vec<ToolSpec> {
            self.0.clone()
        }

        fn preview<'a>(
            &'a self,
            _: &'a ToolRequest,
        ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
            Box::pin(async { Err(ToolRefusal::Invalid) })
        }

        fn run<'a>(&'a self, _: &'a ToolRequest) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
            Box::pin(async { Err(ToolRefusal::Invalid) })
        }
    }

    #[test]
    fn an_mcp_adapter_wins_over_the_ask_tool_of_the_same_name() {
        // The calendar adapter needs a running app; the test below shows that
        // no Ask tool shares its name.
        let own = || -> Vec<Arc<dyn AppTools>> {
            vec![
                Arc::new(McpMailTools),
                Arc::new(Fixed(super::super::tools::mail::label_specs())),
                Arc::new(McpBrowseTools),
                Arc::new(McpBrowseActTools),
                Arc::new(Fixed(super::super::tools::invitation::tool_specs())),
            ]
        };
        let ask = INNER
            .iter()
            .map(|name| spec(name, app_tools::Risk::Read, json!({"type": "object"})))
            .collect();
        let specs = compose(own(), Arc::new(Fixed(ask))).specs();
        let declared: Vec<ToolSpec> = own().iter().flat_map(|member| member.specs()).collect();
        let mut compared = 0;
        for row in CATALOG {
            let Some(adapter) = declared.iter().find(|tool| tool.def.name == row.inner) else {
                continue;
            };
            let answered = inner_spec(row, &specs).expect("offered");
            assert_eq!(
                answered.def.description, adapter.def.description,
                "{}",
                row.name
            );
            assert_eq!(answered.def.schema, adapter.def.schema, "{}", row.name);
            compared += 1;
        }
        assert!(compared > 0);
    }

    /// The tool names a file declares: its `const X: &str = "name";` lines
    /// above the tests.
    fn tool_names(source: &str) -> Vec<&str> {
        let code = source.split("#[cfg(test)]").next().unwrap_or_default();
        code.lines()
            .filter_map(|line| {
                let line = line.trim();
                let line = line.strip_prefix("pub(crate) ").unwrap_or(line);
                let (_, literal) = line.strip_prefix("const ")?.split_once(": &str = \"")?;
                literal.strip_suffix("\";")
            })
            .filter(|name| name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
            .collect()
    }

    #[test]
    fn only_the_listed_names_are_offered_twice() {
        /// Names two members offer on purpose. None: the mail writing tools are
        /// Ask tools now (T-1336), so each name is declared once.
        const SHARED: &[&str] = &[];
        const ASK: &[&str] = &[
            include_str!("../assist_tools/browser.rs"),
            include_str!("../assist_tools/pdf.rs"),
            include_str!("../assist_tools/mail_read.rs"),
            include_str!("../assist_tools/mail_org.rs"),
            include_str!("../assist_tools/mail_send.rs"),
            include_str!("../assist_tools/calendar_read.rs"),
            include_str!("../assist_tools/calendar_write.rs"),
            include_str!("../assist_tools/notes.rs"),
            include_str!("../assist_tools/tasks.rs"),
            include_str!("../assist_tools/settings.rs"),
            include_str!("../assist_tools/data.rs"),
            include_str!("../assist_tools/sandbox.rs"),
            include_str!("tools/mail.rs"),
            include_str!("tools/calendar.rs"),
            include_str!("tools/invitation.rs"),
            include_str!("tools/mail_write.rs"),
            // Adapters with no tool yet (T-1331): members of `build` too, with
            // no name to read.
            include_str!("../assist_tools/mail_folders.rs"),
            include_str!("../assist_tools/mail_more.rs"),
            include_str!("../assist_tools/mail_later.rs"),
            include_str!("../assist_tools/mail_drafts.rs"),
            include_str!("../assist_tools/mail_files.rs"),
            include_str!("../assist_tools/mail_people.rs"),
            include_str!("../assist_tools/mail_rules.rs"),
            include_str!("../assist_tools/calendar_more.rs"),
            include_str!("../assist_tools/calendar_series.rs"),
            include_str!("../assist_tools/calendar_guests.rs"),
            include_str!("../assist_tools/calendar_files.rs"),
            include_str!("../assist_tools/tabs.rs"),
            include_str!("../assist_tools/spaces.rs"),
            include_str!("../assist_tools/saved.rs"),
            include_str!("../assist_tools/downloads.rs"),
            include_str!("../assist_tools/page_tools.rs"),
            include_str!("../assist_tools/app_views.rs"),
        ];
        const OWN: &[&str] = &[
            include_str!("tools/browse.rs"),
            include_str!("tools/browse_act.rs"),
        ];
        // A new Ask adapter has to be listed above: `build` makes one member per
        // adapter, and two for mail.rs, which holds the mail list and the label.
        let registry = include_str!("../assist_tools/mod.rs");
        let build = registry
            .split("pub(crate) fn build(")
            .nth(1)
            .and_then(|rest| rest.split("Composite::new(members)").next())
            .expect("build");
        assert_eq!(build.matches("Arc::new(").count(), ASK.len() + 1);

        let mut seen = HashSet::new();
        let mut twice = Vec::new();
        for source in ASK.iter().chain(OWN) {
            for name in tool_names(source) {
                if !seen.insert(name) {
                    twice.push(name);
                }
            }
        }
        assert!(!seen.is_empty(), "no tool name was read");
        assert_eq!(twice, SHARED);
    }

    #[test]
    fn the_outside_names_are_the_same_as_before() {
        // The names outside AI apps may call, in catalog order. Four adapters
        // moved to the Ask tools (T-1317), and no name changed with them.
        let names: Vec<&str> = CATALOG.iter().map(|row| row.name).collect();
        assert_eq!(
            names,
            [
                "tabs_list",
                "mail_search",
                "mail_read",
                "mail_open_now",
                "calendar_list",
                "calendar_free_slots",
                "history_search",
                "downloads_list",
                "mail_accounts",
                "mail_folders",
                "mail_list",
                "page_read",
                "calendar_calendars",
                "mail_mark_read",
                "mail_flag",
                "mail_move",
                "mail_archive",
                "mail_trash",
                "mail_delete",
                "mail_label",
                "calendar_create",
                "calendar_update",
                "calendar_delete",
                "mail_draft",
                "mail_reply",
                "mail_forward",
                "mail_send",
                "mail_invitation",
                "calendar_respond",
                "browse_open",
                "browse_read",
                "browse_scroll",
                "browse_click",
                "browse_type",
                "browse_select",
            ]
        );
    }
}
