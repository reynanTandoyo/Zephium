//! Calendar tools for outside AI apps: `calendar_calendars` lists the
//! calendars (T-1059), so the app has an id to give `calendar_list`. One line
//! per calendar: `calendar_id | name | read-only, sign-in needed or writable`.
//! The account
//! address and the colour are never part of the answer. The tool refuses while
//! a private window is in front.

#![cfg(feature = "work-product")]

use serde_json::{json, Value};
use zephium_calendar::api::CalendarV1;
use zephium_core::work::model::WorkModelTool;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
    MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;

const CALENDARS: &str = "calendar_calendars";
/// Longest calendar name in a line, in characters.
const NAME_CHARS: usize = 80;
/// Longest calendar id in a line, in characters.
const ID_CHARS: usize = 64;
/// Most lines the answer holds.
const MAX_LINES: usize = 100;

pub(crate) const ROWS: &[Row] = &[Row {
    group: "calendar_find",
    action: "calendars",
    inner: "calendar_calendars",
    outside: true,
}];

/// The calendar tools an outside AI app may call.
pub(crate) struct McpCalendarTools {
    app: tauri::AppHandle,
}

impl McpCalendarTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

// -- pure parts --------------------------------------------------------------

/// Text from outside on one line: every control character and run of white
/// space becomes one space, and at most `max_chars` characters stay.
fn one_line(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut gap = false;
    for ch in text.chars() {
        if ch.is_control() || ch.is_whitespace() {
            gap = !out.is_empty();
            continue;
        }
        if gap {
            out.push(' ');
            gap = false;
        }
        out.push(ch);
    }
    out.chars().take(max_chars).collect()
}

/// The arguments of a tool that takes none: an empty object or `null`.
fn no_arguments(args: &Value) -> bool {
    match args {
        Value::Null => true,
        Value::Object(_) => only_keys(args, &[]),
        _ => false,
    }
}

/// Checks the arguments of a call: the tool has none.
fn check(name: &str, args: &Value) -> Result<(), ToolRefusal> {
    if name == CALENDARS && no_arguments(args) {
        Ok(())
    } else {
        Err(ToolRefusal::Invalid)
    }
}

/// What a refused calendar write says when the account must sign in again.
const SIGN_IN: &str = "The person has to sign in to this calendar account again.";
/// What a refused calendar write says when the calendar is read-only.
const READ_ONLY: &str = "This calendar cannot be changed.";

/// The sentence for a refused write to the calendar `wanted`, or to the one a
/// new event takes when none is named; `None` keeps the refusal's own.
fn write_reason(
    calendars: &[CalendarV1],
    signed_out: &[String],
    wanted: Option<&str>,
) -> Option<&'static str> {
    let calendar = match wanted {
        Some(id) => calendars.iter().find(|calendar| calendar.id == id),
        None => calendars
            .iter()
            .find(|calendar| !calendar.read_only && calendar.visible),
    }?;
    if calendar.read_only {
        Some(READ_ONLY)
    } else if signed_out.contains(&calendar.account_id) {
        Some(SIGN_IN)
    } else {
        None
    }
}

/// [`write_reason`] for one call of an AI app, from the calendar module.
pub(crate) fn refused_write(
    app: &tauri::AppHandle,
    tool: &str,
    args: &Value,
) -> Option<&'static str> {
    let wanted = args.get("calendar").and_then(Value::as_str);
    let applies = match tool {
        "calendar_create" => true,
        "calendar_update" | "calendar_delete" | "calendar_respond" => wanted.is_some(),
        _ => false,
    };
    if !applies {
        return None;
    }
    let service = crate::calendar::ask_service(app).ok()?;
    write_reason(&service.calendars(), &service.sign_in_failed(), wanted)
}

/// One line of the answer, with no account address and no colour.
fn calendar_line(calendar: &CalendarV1, signed_out: &[String]) -> String {
    format!(
        "{} | {} | {}",
        one_line(&calendar.id, ID_CHARS),
        one_line(&calendar.name, NAME_CHARS),
        if calendar.read_only {
            "read-only"
        } else if signed_out.contains(&calendar.account_id) {
            "sign-in needed"
        } else {
            "writable"
        }
    )
}

/// The answer: at most [`MAX_LINES`] lines within [`MAX_RESULT_BYTES`]; a line
/// that does not fit whole is left out, never cut.
fn calendar_lines(calendars: &[CalendarV1], signed_out: &[String]) -> String {
    let mut out = String::new();
    for calendar in calendars.iter().take(MAX_LINES) {
        let line = calendar_line(calendar, signed_out);
        let extra = line.len() + usize::from(!out.is_empty());
        if out.len() + extra > MAX_RESULT_BYTES {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line);
    }
    if out.is_empty() {
        "No calendars.".to_owned()
    } else {
        out
    }
}

pub(crate) fn tool_specs() -> Vec<ToolSpec> {
    vec![ToolSpec {
        def: WorkModelTool {
            name: CALENDARS.to_owned(),
            description: "List the calendars: one line per calendar with its id, its name and \
                          whether it is read-only, writable or needs a new sign-in. Use the id with calendar_list."
                .to_owned(),
            schema: json!({
                "type": "object",
                "properties": {},
                "required": [],
                "additionalProperties": false,
            }),
            strict: false,
        },
        source: Source::Calendar,
        risk: Risk::ReadPrivate,
    }]
}

// -- the tool ------------------------------------------------------------------

fn private_now() -> Result<(), ToolRefusal> {
    if crate::private_window::private_in_front() {
        Err(ToolRefusal::Private)
    } else {
        Ok(())
    }
}

impl AppTools for McpCalendarTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            check(&request.name, &request.args)?;
            Ok(ToolPreview {
                label: "List the calendars".to_owned(),
                ..ToolPreview::default()
            })
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            check(&request.name, &request.args)?;
            let service =
                crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
            let (calendars, signed_out) = tokio::task::spawn_blocking(move || {
                (service.calendars(), service.sign_in_failed())
            })
            .await
            .map_err(|_| ToolRefusal::Unavailable)?;
            Ok(ToolOutput {
                content: calendar_lines(&calendars, &signed_out),
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calendar(id: &str, name: &str, read_only: bool) -> CalendarV1 {
        CalendarV1 {
            id: id.to_owned(),
            account_id: "someone@example.com".to_owned(),
            url: "https://dav.example.com/secret/path/".to_owned(),
            name: name.to_owned(),
            color: Some("#FF8800".to_owned()),
            read_only,
            visible: true,
        }
    }

    #[test]
    fn a_fixed_list_is_one_line_per_calendar_with_the_read_only_flag() {
        let list = [
            calendar("cal-1", "Work", false),
            calendar("cal-2", "Holidays", true),
        ];
        assert_eq!(
            calendar_lines(&list, &[]),
            "cal-1 | Work | writable\ncal-2 | Holidays | read-only"
        );
    }

    #[test]
    fn no_account_address_url_or_colour_is_in_the_answer() {
        let text = calendar_lines(&[calendar("cal-1", "Work", false)], &[]);
        assert!(!text.contains("someone@example.com"));
        assert!(!text.contains("dav.example.com"));
        assert!(!text.contains("FF8800"));
    }

    #[test]
    fn long_names_are_cut_and_control_characters_are_removed() {
        let long = "n".repeat(200);
        let line = calendar_line(&calendar("cal-1", &long, false), &[]);
        assert_eq!(line, format!("cal-1 | {} | writable", "n".repeat(80)));

        let line = calendar_line(&calendar("cal-2", "a\r\nb\tc\u{7}d\u{0}e", true), &[]);
        assert_eq!(line, "cal-2 | a b c d e | read-only");
        assert_eq!(
            calendar_lines(&[calendar("c", "x\ny", true)], &[])
                .lines()
                .count(),
            1
        );
    }

    #[test]
    fn at_most_one_hundred_lines_and_an_empty_list_says_so() {
        let many: Vec<CalendarV1> = (0..150)
            .map(|n| calendar(&format!("cal-{n}"), "Name", false))
            .collect();
        let text = calendar_lines(&many, &[]);
        assert_eq!(text.lines().count(), MAX_LINES);
        assert!(text.len() <= MAX_RESULT_BYTES);
        assert_eq!(calendar_lines(&[], &[]), "No calendars.");
    }

    #[test]
    fn a_signed_out_account_is_not_listed_as_writable() {
        let out = ["someone@example.com".to_owned()];
        let list = [
            calendar("cal-1", "Work", false),
            calendar("cal-2", "Holidays", true),
        ];
        assert_eq!(
            calendar_lines(&list, &out),
            "cal-1 | Work | sign-in needed\ncal-2 | Holidays | read-only"
        );
        assert_eq!(write_reason(&list, &out, Some("cal-1")), Some(SIGN_IN));
        assert_eq!(write_reason(&list, &out, None), Some(SIGN_IN));
        assert_eq!(write_reason(&list, &out, Some("cal-2")), Some(READ_ONLY));
        assert_eq!(write_reason(&list, &[], Some("cal-1")), None);
        assert_eq!(write_reason(&list, &out, Some("cal-9")), None);
    }

    #[test]
    fn extra_argument_keys_are_invalid_and_no_arguments_are_valid() {
        assert_eq!(check(CALENDARS, &json!({})), Ok(()));
        assert_eq!(check(CALENDARS, &Value::Null), Ok(()));
        assert_eq!(
            check(CALENDARS, &json!({ "calendar": "cal-1" })),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(check(CALENDARS, &json!([])), Err(ToolRefusal::Invalid));
        assert_eq!(
            check("calendar_list", &json!({})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn the_spec_is_a_closed_read_private_calendar_tool() {
        let specs = tool_specs();
        assert_eq!(specs.len(), 1);
        let spec = &specs[0];
        assert_eq!(spec.def.name, CALENDARS);
        assert_eq!(spec.source, Source::Calendar);
        assert_eq!(spec.risk, Risk::ReadPrivate);
        assert_eq!(spec.def.schema["additionalProperties"], json!(false));
        assert_eq!(spec.def.schema["properties"], json!({}));
    }
}
