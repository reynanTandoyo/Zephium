//! Read-only PDF tools for Ask Zephium (T-561): `pdf_list_open` and
//! `pdf_read`. Both look only at the documents the PDF reader holds open, never
//! at a path, and never at a PDF that was opened while a private window was in
//! front (the store records that when the document is opened). The text is
//! untrusted data; the service frames it before the model sees it.

use serde_json::{json, Value};
use zephium_work_composition::page_assist::app_tools::{
    cut, only_keys, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview,
    ToolRefusal, ToolRequest, ToolSpec, MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{join_bounded, no_arguments, one_line, private_now, spec};

const LIST: &str = "pdf_list_open";
const READ: &str = "pdf_read";
/// Longest file name in a line, in characters.
const NAME_CHARS: usize = 80;
/// Most characters one `pdf_read` returns.
const MAX_READ_CHARS: u64 = 24_000;
/// Characters one `pdf_read` returns when `max_chars` is not given.
const DEFAULT_READ_CHARS: u64 = 12_000;
/// Furthest `from_char` the tool accepts.
const MAX_FROM_CHAR: u64 = 5_000_000;

pub(crate) struct PdfTools;

/// The checked arguments of `pdf_read`.
#[derive(Clone, Debug, Eq, PartialEq)]
struct ReadArgs {
    document_id: String,
    from_char: usize,
    max_chars: usize,
}

/// The ids the PDF store hands out: `pdf-` and digits.
fn id_ok(id: &str) -> bool {
    id.strip_prefix("pdf-")
        .is_some_and(|n| (1..=10).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

fn optional_uint(
    args: &Value,
    key: &'static str,
    min: u64,
    max: u64,
    default: u64,
) -> Result<u64, ToolRefusal> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(_) => uint_arg(args, key, min, max).ok_or(ToolRefusal::Argument(key)),
    }
}

fn parse_read(args: &Value) -> Result<ReadArgs, ToolRefusal> {
    if !only_keys(args, &["document_id", "from_char", "max_chars"]) {
        return Err(ToolRefusal::Invalid);
    }
    let document_id =
        str_arg(args, "document_id", 64).ok_or(ToolRefusal::Argument("document_id"))?;
    if !id_ok(&document_id) {
        return Err(ToolRefusal::Argument("document_id"));
    }
    let from_char = optional_uint(args, "from_char", 0, MAX_FROM_CHAR, 0)?;
    let max_chars = optional_uint(args, "max_chars", 1, MAX_READ_CHARS, DEFAULT_READ_CHARS)?;
    Ok(ReadArgs {
        document_id,
        from_char: usize::try_from(from_char).map_err(|_| ToolRefusal::Argument("from_char"))?,
        max_chars: usize::try_from(max_chars).map_err(|_| ToolRefusal::Argument("max_chars"))?,
    })
}

/// `<document id> | <file name>`, one line per open PDF.
fn list_text(documents: &[(String, String)]) -> String {
    if documents.is_empty() {
        return "No PDFs are open.".to_owned();
    }
    let lines: Vec<String> = documents
        .iter()
        .map(|(id, name)| format!("{id} | {}", one_line(name, NAME_CHARS)))
        .collect();
    join_bounded(&lines)
}

/// The text with every control character removed except a line break and a
/// tab, within the result bound, followed by the line that says where to
/// continue when more text follows.
fn read_text(text: &str, truncated: bool, from_char: usize) -> String {
    let clean: String = text
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
        .collect();
    let next = from_char + clean.chars().count();
    let tail = format!("\n[more text follows: continue at from_char {next}]");
    let room = if truncated {
        MAX_RESULT_BYTES - tail.len()
    } else {
        MAX_RESULT_BYTES
    };
    let mut out = cut(&clean, room);
    if truncated {
        out.push_str(&tail);
    }
    out
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    vec![
        spec(
            LIST,
            "List the PDFs that are open in Zephium, one per line as: document id | file name.",
            json!({}),
            &[],
            Source::Pdf,
            Risk::ReadPrivate,
        ),
        spec(
            READ,
            "Read the text of an open PDF. Use a document id from pdf_list_open. Long documents are read in parts: continue at the from_char the last line names.",
            json!({
                "document_id": {"type": "string", "maxLength": 64, "description": "A document id from pdf_list_open."},
                "from_char": {"type": "integer", "minimum": 0, "maximum": MAX_FROM_CHAR},
                "max_chars": {"type": "integer", "minimum": 1, "maximum": MAX_READ_CHARS}
            }),
            &["document_id"],
            Source::Pdf,
            Risk::ReadPrivate,
        ),
    ]
}

pub(super) fn preview_of(
    tool: &str,
    args: &Value,
    documents: &[(String, String)],
) -> Result<ToolPreview, ToolRefusal> {
    match tool {
        LIST => {
            if !no_arguments(args) {
                return Err(ToolRefusal::Invalid);
            }
            Ok(ToolPreview {
                label: "List open PDFs".to_owned(),
                ..ToolPreview::default()
            })
        }
        READ => {
            let read = parse_read(args)?;
            let name = documents
                .iter()
                .find(|(id, _)| *id == read.document_id)
                .map(|(_, name)| one_line(name, NAME_CHARS))
                .ok_or(ToolRefusal::NotFound)?;
            Ok(ToolPreview {
                label: "Read a PDF".to_owned(),
                rows: vec![("File".to_owned(), name)],
                body: None,
                items: 0,
            })
        }
        _ => Err(ToolRefusal::Invalid),
    }
}

impl AppTools for PdfTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            preview_of(&request.name, &request.args, &crate::pdf::open_documents())
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            let documents = crate::pdf::open_documents();
            preview_of(&request.name, &request.args, &documents)?;
            let content = if request.name == LIST {
                list_text(&documents)
            } else {
                let read = parse_read(&request.args)?;
                let (text, truncated) =
                    crate::pdf::text_of(&read.document_id, read.from_char, read.max_chars)
                        .ok_or(ToolRefusal::NotFound)?;
                read_text(&text, truncated, read.from_char)
            };
            Ok(ToolOutput {
                content,
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_arguments_are_bounded_and_default() {
        let args = parse_read(&json!({"document_id": "pdf-3"})).unwrap();
        assert_eq!(
            args,
            ReadArgs {
                document_id: "pdf-3".into(),
                from_char: 0,
                max_chars: 12_000
            }
        );
        let args = parse_read(
            &json!({"document_id": "pdf-3", "from_char": 5_000_000, "max_chars": 24_000}),
        )
        .unwrap();
        assert_eq!((args.from_char, args.max_chars), (5_000_000, 24_000));
    }

    #[test]
    fn read_arguments_refuse_everything_else() {
        for (bad, refusal) in [
            (json!({}), ToolRefusal::Argument("document_id")),
            (
                json!({"document_id": ""}),
                ToolRefusal::Argument("document_id"),
            ),
            (
                json!({"document_id": "pdf-"}),
                ToolRefusal::Argument("document_id"),
            ),
            (
                json!({"document_id": "pdf-x"}),
                ToolRefusal::Argument("document_id"),
            ),
            (
                json!({"document_id": "../etc"}),
                ToolRefusal::Argument("document_id"),
            ),
            (
                json!({"document_id": "C:\\a.pdf"}),
                ToolRefusal::Argument("document_id"),
            ),
            (
                json!({"document_id": "pdf-12345678901"}),
                ToolRefusal::Argument("document_id"),
            ),
            (
                json!({"document_id": "x".repeat(300)}),
                ToolRefusal::Argument("document_id"),
            ),
            (
                json!({"document_id": "pdf-1", "from_char": 5_000_001}),
                ToolRefusal::Argument("from_char"),
            ),
            (
                json!({"document_id": "pdf-1", "from_char": -1}),
                ToolRefusal::Argument("from_char"),
            ),
            (
                json!({"document_id": "pdf-1", "max_chars": 0}),
                ToolRefusal::Argument("max_chars"),
            ),
            (
                json!({"document_id": "pdf-1", "max_chars": 24_001}),
                ToolRefusal::Argument("max_chars"),
            ),
            (
                json!({"document_id": "pdf-1", "max_chars": "5"}),
                ToolRefusal::Argument("max_chars"),
            ),
            (
                json!({"document_id": "pdf-1", "path": "C:\\a.pdf"}),
                ToolRefusal::Invalid,
            ),
            (json!(["pdf-1"]), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_read(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn the_list_has_one_clean_line_per_document_and_never_a_path() {
        let docs = vec![
            ("pdf-2".to_owned(), "b\r\n.pdf".to_owned()),
            ("pdf-1".to_owned(), "a".repeat(200)),
        ];
        let text = list_text(&docs);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "pdf-2 | b .pdf");
        assert_eq!(lines[1].len(), "pdf-1 | ".len() + 80);
        assert_eq!(list_text(&[]), "No PDFs are open.");
    }

    #[test]
    fn a_cut_read_names_where_to_continue_and_a_full_read_does_not() {
        let more = read_text("hello\u{7} world", true, 100);
        assert_eq!(
            more,
            "hello world\n[more text follows: continue at from_char 111]"
        );
        assert_eq!(read_text("the end", false, 5), "the end");
        let long = read_text(&"x".repeat(100_000), true, 0);
        assert!(long.len() <= MAX_RESULT_BYTES);
        assert!(long.contains("[more text follows"));
    }

    #[test]
    fn an_unknown_or_unlisted_document_is_not_found_and_list_takes_no_arguments() {
        let docs = vec![("pdf-1".to_owned(), "a.pdf".to_owned())];
        let ok = preview_of(READ, &json!({"document_id": "pdf-1"}), &docs).unwrap();
        assert_eq!(ok.label, "Read a PDF");
        assert_eq!(ok.rows, [("File".to_owned(), "a.pdf".to_owned())]);
        for id in ["pdf-2", "pdf-99"] {
            assert_eq!(
                preview_of(READ, &json!({"document_id": id}), &docs),
                Err(ToolRefusal::NotFound)
            );
        }
        assert_eq!(
            preview_of(READ, &json!({"document_id": "pdf-1"}), &[]),
            Err(ToolRefusal::NotFound)
        );
        assert!(preview_of(LIST, &json!({}), &[]).is_ok());
        assert_eq!(
            preview_of(LIST, &json!({"x": 1}), &[]),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            preview_of("pdf_save", &json!({}), &docs),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn both_tools_are_closed_private_reads() {
        for tool in tool_specs() {
            assert_eq!(tool.source, Source::Pdf);
            assert_eq!(tool.risk, Risk::ReadPrivate);
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        }
    }
}
