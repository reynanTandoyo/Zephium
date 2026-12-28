//! Page tools for outside AI apps (`page_read`, T-1058). The tool reads one
//! normal tab of the profile through the same page port the Ask service uses
//! and hands the app the bounded text of the page. A tab id that is not in the
//! profile's own list (a private tab, another profile's tab, an invented id)
//! is `NotFound`; a private window in front refuses the call. A protected
//! field (password, card, one-time code) is named but its value is never
//! written; no field value is written at all.
#![cfg(feature = "work-product")]

use serde_json::{json, Value};
use zephium_core::work::model::WorkModelTool;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec, MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::{BoxFuture, FieldKind, Passage, Readout, Role};

use crate::page_assist::{all_tabs, read_tab_text, valid_id, TabInfo};

const PAGE_READ: &str = "page_read";
/// Longest tab id the tool accepts, in bytes.
const MAX_TAB_ID: usize = 64;
/// Longest passage or title line, in characters.
const MAX_LINE_CHARS: usize = 600;
/// Longest title shown in a preview, in characters.
const PREVIEW_TITLE_CHARS: usize = 80;
/// The last line of a readout that did not fit.
const CUT: &str = "[cut]";

/// The page-reading tool of the outside-app catalog. It needs no app handle:
/// the tab list and the page read come from the page port.
pub(crate) struct McpBrowseTools;

/// Text that came from a page, on one line: every control character and every
/// run of white space becomes one space, and at most `max_chars` stay.
pub(super) fn one_line(text: &str, max_chars: usize) -> String {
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

/// The `tab` argument: nothing else may be present, and it must look like a
/// tab id. Whether such a tab exists is [`check`]'s question.
fn parse_tab(args: &Value) -> Result<String, ToolRefusal> {
    if !only_keys(args, &["tab"]) {
        return Err(ToolRefusal::Invalid);
    }
    let tab = str_arg(args, "tab", MAX_TAB_ID).ok_or(ToolRefusal::Invalid)?;
    if valid_id(&tab) {
        Ok(tab)
    } else {
        Err(ToolRefusal::Invalid)
    }
}

/// Validates the call against `rows` (the profile's normal tabs) and describes
/// it. Pure: no shell, no window state.
fn check(args: &Value, rows: &[TabInfo]) -> Result<(ToolPreview, TabInfo), ToolRefusal> {
    let tab = parse_tab(args)?;
    let row = rows
        .iter()
        .find(|row| row.id == tab)
        .ok_or(ToolRefusal::NotFound)?;
    let host = one_line(&row.host, 100);
    let title = one_line(&row.title, PREVIEW_TITLE_CHARS);
    let shown = match (host.is_empty(), title.is_empty()) {
        (false, false) => format!("{host} - {title}"),
        (false, true) => host,
        (true, false) => title,
        (true, true) => "Untitled".to_owned(),
    };
    Ok((
        ToolPreview {
            label: "Read the text of one tab".to_owned(),
            rows: vec![("Tab".to_owned(), shown)],
            body: None,
            items: 0,
        },
        row.clone(),
    ))
}

fn kind_name(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Text => "text",
        FieldKind::Search => "search",
        FieldKind::Email => "email",
        FieldKind::Number => "number",
        FieldKind::Password => "password",
        FieldKind::Card => "card",
        FieldKind::OneTimeCode => "one-time code",
        FieldKind::File => "file",
    }
}

/// One passage as one line of plain text, or `None` when it says nothing. No
/// field value is ever written, so a protected field cannot leak one.
pub(super) fn passage_line(passage: &Passage) -> Option<String> {
    let text = one_line(&passage.text, MAX_LINE_CHARS);
    let named = |text: &str| {
        if text.is_empty() {
            "unnamed".to_owned()
        } else {
            text.to_owned()
        }
    };
    match passage.role {
        Role::Field(kind) => Some(format!("[field: {} ({})]", named(&text), kind_name(kind))),
        Role::Button => Some(format!("[button: {}]", named(&text))),
        Role::Select => Some(format!("[select: {}]", named(&text))),
        Role::Slider => Some(format!("[slider: {}]", named(&text))),
        Role::Checkbox { checked } => Some(format!(
            "[checkbox: {} ({})]",
            named(&text),
            if checked { "checked" } else { "unchecked" }
        )),
        _ if text.is_empty() => None,
        Role::Heading(level) => Some(format!("{} {text}", "#".repeat(level.clamp(1, 6).into()))),
        Role::ListItem { .. } => Some(format!("- {text}")),
        Role::Text | Role::Cell | Role::Link { .. } | Role::Other => Some(text),
    }
}

/// `readout` as plain text: the title, then the passages in order. Chrome and
/// side regions are shed first when the page is larger than the bound; a
/// readout that still does not fit is cut on a line boundary, and a cut or a
/// shed ends with a `[cut]` line. At most [`MAX_RESULT_BYTES`] bytes.
fn render(readout: &Readout) -> String {
    render_with(readout, passage_line)
}

/// [`render`] with `line` writing each passage; a passage it answers `None`
/// for is left out.
pub(super) fn render_with(readout: &Readout, line: impl Fn(&Passage) -> Option<String>) -> String {
    let title = readout
        .title
        .as_deref()
        .map(|title| one_line(title, MAX_LINE_CHARS))
        .filter(|title| !title.is_empty());
    let head = title.map(|title| format!("Title: {title}"));
    // Bytes kept free for the closing line and its break.
    let budget = MAX_RESULT_BYTES - CUT.len() - 1;
    let mut keep_region = 2u8;
    loop {
        let mut lines: Vec<String> = head.iter().cloned().collect();
        lines.extend(
            readout
                .passages
                .iter()
                .filter(|passage| passage.region <= keep_region)
                .filter_map(&line),
        );
        let shed = readout
            .passages
            .iter()
            .any(|passage| passage.region > keep_region);
        let size: usize = lines.iter().map(|line| line.len() + 1).sum();
        if size <= MAX_RESULT_BYTES && !shed {
            return lines.join("\n");
        }
        if size <= budget || keep_region == 0 {
            let mut out = String::new();
            for line in &lines {
                let extra = line.len() + usize::from(!out.is_empty());
                if out.len() + extra > budget {
                    break;
                }
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(line);
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(CUT);
            return out;
        }
        keep_region -= 1;
    }
}

/// Reading an open tab is an action of `tabs_find` for outside AI apps.
pub(crate) const ROWS: &[Row] = &[Row {
    group: "tabs_find",
    action: "read",
    inner: PAGE_READ,
    outside: true,
}];

fn tool_specs() -> Vec<ToolSpec> {
    vec![ToolSpec {
        def: WorkModelTool {
            name: PAGE_READ.to_owned(),
            description: "Read the text of one open tab: its title, then its headings, text, \
list items, links, buttons and form fields in order. Form values are never included. Use a tab id \
from tabs_list."
                .to_owned(),
            schema: json!({
                "type": "object",
                "properties": {
                    "tab": {
                        "type": "string",
                        "maxLength": MAX_TAB_ID,
                        "description": "A tab id from tabs_find."
                    }
                },
                "required": ["tab"],
                "additionalProperties": false,
            }),
            strict: false,
        },
        source: Source::Browser,
        risk: Risk::ReadPrivate,
    }]
}

/// A private window in front refuses the call.
pub(super) fn private_now() -> Result<(), ToolRefusal> {
    if crate::private_window::private_in_front() {
        Err(ToolRefusal::Private)
    } else {
        Ok(())
    }
}

impl AppTools for McpBrowseTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            if request.name != PAGE_READ {
                return Err(ToolRefusal::NotFound);
            }
            private_now()?;
            let rows = all_tabs(&request.profile);
            check(&request.args, &rows).map(|(preview, _)| preview)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            if request.name != PAGE_READ {
                return Err(ToolRefusal::NotFound);
            }
            private_now()?;
            // Looked up again now: a tab closed since the preview is NotFound.
            let rows = all_tabs(&request.profile);
            let (_, row) = check(&request.args, &rows)?;
            let readout = read_tab_text(&row.id)
                .await
                .ok_or(ToolRefusal::Unavailable)?;
            Ok(ToolOutput {
                content: render(&readout),
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passage(id: u16, role: Role, text: &str) -> Passage {
        Passage {
            id,
            role,
            text: text.to_owned(),
            verbatim: false,
            value: None,
            region: 0,
            href: None,
        }
    }

    fn readout(passages: Vec<Passage>) -> Readout {
        Readout {
            epoch: 1,
            read: 1,
            title: Some("A page".to_owned()),
            passages,
        }
    }

    fn row(id: &str) -> TabInfo {
        TabInfo {
            id: id.to_owned(),
            space: "space".to_owned(),
            host: "a.example".to_owned(),
            title: "Hello\nworld".to_owned(),
        }
    }

    #[test]
    fn render_keeps_order_and_marks_headings_lists_and_links() {
        let mut link = passage(4, Role::Link { same_site: false }, "Elsewhere");
        link.href = Some("https://other.example/secret?token=1".to_owned());
        let text = render(&readout(vec![
            passage(1, Role::Heading(1), "Top"),
            passage(2, Role::Text, "Some\ntext"),
            passage(3, Role::ListItem { ordered: true }, "First"),
            link,
            passage(5, Role::Heading(3), "Deep"),
            passage(6, Role::Text, "   "),
        ]));
        assert_eq!(
            text,
            "Title: A page\n# Top\nSome text\n- First\nElsewhere\n### Deep"
        );
        assert!(!text.contains("other.example"));
    }

    #[test]
    fn render_never_prints_the_value_of_a_protected_field() {
        let mut fields = Vec::new();
        for (index, kind) in [
            FieldKind::Password,
            FieldKind::Card,
            FieldKind::OneTimeCode,
            FieldKind::Text,
        ]
        .into_iter()
        .enumerate()
        {
            let mut field = passage(index as u16, Role::Field(kind), "Label");
            field.value = Some("hunter2-4111111111111111-123456".to_owned());
            fields.push(field);
        }
        let text = render(&readout(fields));
        assert!(!text.contains("hunter2"));
        assert!(!text.contains("4111"));
        assert!(!text.contains("123456"));
        assert_eq!(
            text,
            "Title: A page\n[field: Label (password)]\n[field: Label (card)]\n\
[field: Label (one-time code)]\n[field: Label (text)]"
        );
    }

    #[test]
    fn render_is_cut_at_the_bound_with_a_last_cut_line() {
        let passages: Vec<Passage> = (0..200)
            .map(|id| passage(id, Role::Text, &"word ".repeat(100)))
            .collect();
        let text = render(&readout(passages));
        assert!(text.len() <= MAX_RESULT_BYTES);
        assert!(text.ends_with("\n[cut]"));
        assert!(text.starts_with("Title: A page\n"));
    }

    #[test]
    fn render_sheds_chrome_before_cutting_the_main_text() {
        let mut passages: Vec<Passage> = (0..100)
            .map(|id| {
                let mut chrome = passage(id, Role::Text, &"nav ".repeat(100));
                chrome.region = 2;
                chrome
            })
            .collect();
        passages.push(passage(100, Role::Text, "The article"));
        let text = render(&readout(passages));
        assert!(text.contains("The article"));
        assert!(!text.contains("nav"));
        assert!(text.ends_with("\n[cut]"));
    }

    #[test]
    fn a_bad_tab_argument_is_invalid() {
        let rows = [row("tab-1")];
        for bad in [
            json!({}),
            json!({ "tab": "" }),
            json!({ "tab": "tab\u{7}1" }),
            json!({ "tab": "tab\r1" }),
            json!({ "tab": "tab 1" }),
            json!({ "tab": "x".repeat(65) }),
            json!({ "tab": 5 }),
            json!({ "tab": "tab-1", "extra": 1 }),
            json!(["tab-1"]),
            Value::Null,
        ] {
            assert_eq!(
                check(&bad, &rows).map(|_| ()),
                Err(ToolRefusal::Invalid),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_tab_outside_the_profiles_list_is_not_found() {
        let rows = [row("tab-1")];
        assert_eq!(
            check(&json!({ "tab": "tab-2" }), &rows).map(|_| ()),
            Err(ToolRefusal::NotFound)
        );
        assert_eq!(
            check(&json!({ "tab": "tab-1" }), &[]).map(|_| ()),
            Err(ToolRefusal::NotFound)
        );
        let (preview, found) = check(&json!({ "tab": "tab-1" }), &rows).unwrap();
        assert_eq!(found.id, "tab-1");
        assert_eq!(preview.label, "Read the text of one tab");
        assert_eq!(
            preview.rows,
            [("Tab".to_owned(), "a.example - Hello world".to_owned())]
        );
        assert_eq!(preview.body, None);
    }

    #[test]
    fn the_spec_is_closed_and_classed_as_the_design_says() {
        let specs = tool_specs();
        assert_eq!(specs.len(), 1);
        let tool = &specs[0];
        assert_eq!(tool.def.name, "page_read");
        assert_eq!(tool.source, Source::Browser);
        assert_eq!(tool.risk, Risk::ReadPrivate);
        assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        assert_eq!(tool.def.schema["required"], json!(["tab"]));
        assert_eq!(tool.def.schema["properties"]["tab"]["maxLength"], json!(64));
    }
}
