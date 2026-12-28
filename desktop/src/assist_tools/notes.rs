//! Notes for Ask Zephium (T-564): `notes_search`, `note_read`, `note_create`,
//! `note_edit` and `note_delete` (T-1406). Every call goes through the shell's note command queue, the
//! one the Notes page uses, so the notes service keeps its own rules. An edit
//! carries the revision the model read and is refused by the service when the
//! note changed since. A delete only moves the note to the trash, so it can be
//! undone; nothing here removes a note for good. A note that is
//! too long to be read whole is never edited from a partial view.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::Manager as _;
use zephium_core::ids::ProfileId;
use zephium_core::notes::{valid_revision, NoteCall, NoteError, NoteQuery, NoteResponse};
use zephium_core::ports::store::Store as _;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    cut, only_keys, opt_str_arg, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput,
    ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::UndoAction;

use super::common::{feature_gate, fresh_request_id, join_bounded, one_line, private_now, spec};

const SEARCH: &str = "notes_search";
const READ: &str = "note_read";
const CREATE: &str = "note_create";
const EDIT: &str = "note_edit";
const DELETE: &str = "note_delete";
const MAX_QUERY: usize = 200;
/// Largest note text a call reads or writes, in bytes.
const MAX_MARKDOWN: usize = 24 * 1024;
const TITLE_CHARS: usize = 100;
const WAIT: Duration = Duration::from_secs(8);
/// What the model reads when the note changed under it.
const CONFLICT: &str = "The note changed since you read it. Read it again before editing.";
const TOO_LONG: &str = "This note is too long to edit here.";

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "personal_find",
        action: "notes",
        inner: "notes_search",
        outside: false,
    },
    Row {
        group: "personal_find",
        action: "note",
        inner: "note_read",
        outside: false,
    },
    Row {
        group: "personal_change",
        action: "create_note",
        inner: "note_create",
        outside: false,
    },
    Row {
        group: "personal_change",
        action: "edit_note",
        inner: "note_edit",
        outside: false,
    },
    Row {
        group: "personal_change",
        action: "delete_note",
        inner: "note_delete",
        outside: false,
    },
];

pub(crate) struct NotesTools {
    app: tauri::AppHandle,
    store: Arc<zephium_store::SqliteStore>,
}

impl NotesTools {
    pub(crate) fn new(app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { app, store }
    }
}

// -- pure parts --------------------------------------------------------------

fn id_arg(args: &Value) -> Result<String, ToolRefusal> {
    let id = str_arg(args, "id", 64).ok_or(ToolRefusal::Argument("id"))?;
    zephium_core::resources::valid_id(&id)
        .then_some(id)
        .ok_or(ToolRefusal::Argument("id"))
}

/// The note text: 1 byte to 24 KiB, no NUL.
fn markdown_arg(args: &Value) -> Result<String, ToolRefusal> {
    let text = str_arg(args, "markdown", MAX_MARKDOWN).ok_or(ToolRefusal::Argument("markdown"))?;
    (text.len() <= MAX_MARKDOWN && !text.contains('\0'))
        .then_some(text)
        .ok_or(ToolRefusal::Argument("markdown"))
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SearchArgs {
    query: String,
    limit: u16,
}

fn parse_search(args: &Value) -> Result<SearchArgs, ToolRefusal> {
    if !only_keys(args, &["query", "limit"]) {
        return Err(ToolRefusal::Invalid);
    }
    let query = opt_str_arg(args, "query", MAX_QUERY)
        .map_err(|_| ToolRefusal::Argument("query"))?
        .unwrap_or_default();
    let limit = match args.get("limit") {
        None | Some(Value::Null) => 8,
        Some(_) => uint_arg(args, "limit", 1, 10).ok_or(ToolRefusal::Argument("limit"))?,
    };
    Ok(SearchArgs {
        query,
        limit: u16::try_from(limit).map_err(|_| ToolRefusal::Argument("limit"))?,
    })
}

fn parse_read(args: &Value) -> Result<String, ToolRefusal> {
    if !only_keys(args, &["id"]) {
        return Err(ToolRefusal::Invalid);
    }
    id_arg(args)
}

fn parse_create(args: &Value) -> Result<String, ToolRefusal> {
    if !only_keys(args, &["markdown"]) {
        return Err(ToolRefusal::Invalid);
    }
    markdown_arg(args)
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct EditArgs {
    id: String,
    base_revision: String,
    markdown: String,
}

fn parse_edit(args: &Value) -> Result<EditArgs, ToolRefusal> {
    if !only_keys(args, &["id", "base_revision", "markdown"]) {
        return Err(ToolRefusal::Invalid);
    }
    let base_revision =
        str_arg(args, "base_revision", 64).ok_or(ToolRefusal::Argument("base_revision"))?;
    if !valid_revision(&base_revision) {
        return Err(ToolRefusal::Argument("base_revision"));
    }
    Ok(EditArgs {
        id: id_arg(args)?,
        base_revision,
        markdown: markdown_arg(args)?,
    })
}

/// The note's title: its first non-empty line without heading marks.
fn title_of(markdown: &str) -> String {
    let line = markdown
        .lines()
        .map(|line| line.trim().trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .unwrap_or("Untitled");
    one_line(line, TITLE_CHARS)
}

fn when_text(millis: &str) -> String {
    millis
        .parse::<i64>()
        .ok()
        .and_then(|ms| zephium_calendar::jiff::Timestamp::from_millisecond(ms).ok())
        .map(|at| at.strftime("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| "unknown".to_owned())
}

/// `<id> | <title> | <modified>` per note.
fn list_text(rows: &[(String, String, String)]) -> String {
    if rows.is_empty() {
        return "No notes matched.".to_owned();
    }
    let lines: Vec<String> = rows
        .iter()
        .map(|(id, title, modified)| {
            format!(
                "{id} | {} | {}",
                one_line(title, TITLE_CHARS),
                when_text(modified)
            )
        })
        .collect();
    join_bounded(&lines)
}

/// A note as the model reads it: a revision line, a notice when the text is
/// cut or the note cannot be edited, then the markdown cut at 24 KiB.
fn read_text(revision: &str, markdown: &str, editable: bool) -> String {
    let mut out = format!("revision: {revision}\n");
    if markdown.len() > MAX_MARKDOWN {
        out.push_str("(cut: this note is longer than can be shown; it cannot be edited here)\n");
    } else if !editable {
        out.push_str("(this note cannot be edited)\n");
    }
    out.push_str(&cut(markdown, MAX_MARKDOWN));
    out
}

/// What a note-service error means to the model. A refusal of the call, or a
/// result line the model can act on.
fn error_outcome(error: NoteError) -> Result<String, ToolRefusal> {
    match error {
        NoteError::NotFound => Err(ToolRefusal::NotFound),
        NoteError::Invalid => Err(ToolRefusal::Invalid),
        NoteError::TooLarge => Ok(TOO_LONG.to_owned()),
        NoteError::ReadOnly => Ok("This note cannot be edited.".to_owned()),
        _ => Err(ToolRefusal::Unavailable),
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let id =
        json!({"type": "string", "maxLength": 64, "description": "A note id from notes_search."});
    let markdown = json!({"type": "string", "maxLength": MAX_MARKDOWN, "description": "The note text. The first line is the title."});
    vec![
        spec(
            SEARCH,
            "Search the person's notes. One per line as: id | title | modified.",
            json!({"query": {"type": "string", "maxLength": MAX_QUERY}, "limit": {"type": "integer", "minimum": 1, "maximum": 10}}),
            &[],
            Source::Notes,
            Risk::ReadPrivate,
        ),
        spec(
            READ,
            "Read one note. The first line is its revision; give that revision to note_edit.",
            json!({"id": id.clone()}),
            &["id"],
            Source::Notes,
            Risk::ReadPrivate,
        ),
        spec(
            CREATE,
            "Create a new note from markdown text. The first line is the title.",
            json!({"markdown": markdown.clone()}),
            &["markdown"],
            Source::Notes,
            Risk::Change,
        ),
        spec(
            EDIT,
            "Replace the text of a note. base_revision must be the revision note_read printed; the edit is refused if the note changed since.",
            json!({
                "id": id.clone(),
                "base_revision": {"type": "string", "maxLength": 64, "description": "The revision note_read printed."},
                "markdown": markdown
            }),
            &["id", "base_revision", "markdown"],
            Source::Notes,
            Risk::Change,
        ),
        spec(
            DELETE,
            "Delete a note. It goes to the trash, and the person can undo it.",
            json!({"id": id}),
            &["id"],
            Source::Notes,
            Risk::Change,
        ),
    ]
}

/// Validates a call and describes it. No store, no shell.
pub(super) fn check(tool: &str, args: &Value) -> Result<ToolPreview, ToolRefusal> {
    let mut preview = ToolPreview::default();
    match tool {
        SEARCH => {
            parse_search(args)?;
            preview.label = "Search your notes".to_owned();
        }
        READ => {
            parse_read(args)?;
            preview.label = "Read a note".to_owned();
        }
        CREATE => {
            let markdown = parse_create(args)?;
            preview.label = "Create a note".to_owned();
            preview.items = 1;
            preview.rows = vec![("Title".to_owned(), title_of(&markdown))];
            preview.body = Some(markdown);
        }
        EDIT => {
            let edit = parse_edit(args)?;
            preview.label = "Edit a note".to_owned();
            preview.items = 1;
            preview.rows = vec![("Title".to_owned(), title_of(&edit.markdown))];
            preview.body = Some(edit.markdown);
        }
        DELETE => {
            parse_read(args)?;
            preview.label = "Delete a note".to_owned();
            preview.items = 1;
        }
        _ => return Err(ToolRefusal::Invalid),
    }
    Ok(preview)
}

// -- the shell ---------------------------------------------------------------

impl NotesTools {
    fn gate(&self) -> Result<(), ToolRefusal> {
        private_now()?;
        feature_gate(zephium_core::preferences::feature_enabled(
            |key| self.store.app_setting(key),
            "notes",
        ))
    }

    async fn call(&self, profile: ProfileId, call: NoteCall) -> Result<NoteResponse, ToolRefusal> {
        if !call.validate() {
            return Err(ToolRefusal::Invalid);
        }
        let shell = self.app.state::<zephium_app::Handle>().inner().clone();
        let receiver = shell.note_call(profile, call);
        let reply = tokio::task::spawn_blocking(move || receiver.recv_timeout(WAIT))
            .await
            .map_err(|_| ToolRefusal::Unavailable)?
            .map_err(|_| ToolRefusal::Unavailable)?;
        // A reply for another profile is never taken for this one.
        match (&reply.profile, &reply.response) {
            (Some(owner), _) if *owner == profile.to_string() => Ok(reply.response),
            (None, NoteResponse::Error { .. }) => Ok(reply.response),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    async fn get(
        &self,
        profile: ProfileId,
        id: &str,
    ) -> Result<zephium_core::notes::NoteRecord, ToolRefusal> {
        match self
            .call(profile, NoteCall::Get { id: id.to_owned() })
            .await?
        {
            NoteResponse::Record { record } => Ok(record),
            NoteResponse::Error { error } => Err(match error {
                NoteError::NotFound => ToolRefusal::NotFound,
                _ => ToolRefusal::Unavailable,
            }),
            _ => Err(ToolRefusal::Unavailable),
        }
    }
}

impl AppTools for NotesTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            let mut preview = check(&request.name, &request.args)?;
            if request.name == DELETE {
                let record = self
                    .get(request.profile, &parse_read(&request.args)?)
                    .await?;
                preview.rows = vec![("Title".to_owned(), title_of(&record.markdown))];
            }
            Ok(preview)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            check(&request.name, &request.args)?;
            let profile = request.profile;
            let mut undo = None;
            let content = match request.name.as_str() {
                SEARCH => {
                    let args = parse_search(&request.args)?;
                    let response = self
                        .call(
                            profile,
                            NoteCall::List {
                                query: NoteQuery {
                                    search: args.query,
                                    trashed: false,
                                    after: None,
                                    limit: args.limit,
                                },
                            },
                        )
                        .await?;
                    match response {
                        NoteResponse::Page { items, .. } => {
                            let rows: Vec<_> = items
                                .into_iter()
                                .take(usize::from(args.limit))
                                .map(|note| (note.id, note.title, note.modified_at))
                                .collect();
                            list_text(&rows)
                        }
                        NoteResponse::Error { error } => error_outcome(error)?,
                        _ => return Err(ToolRefusal::Unavailable),
                    }
                }
                READ => {
                    let record = self.get(profile, &parse_read(&request.args)?).await?;
                    read_text(
                        &record.summary.revision,
                        &record.markdown,
                        record.summary.editable,
                    )
                }
                CREATE => {
                    let markdown = parse_create(&request.args)?;
                    let response = self
                        .call(
                            profile,
                            NoteCall::Create {
                                request_id: fresh_request_id(),
                                markdown,
                            },
                        )
                        .await?;
                    match response {
                        NoteResponse::Applied { summary, .. } => {
                            undo = Some(UndoAction::NoteCreate {
                                id: summary.id.to_string(),
                            });
                            format!(
                                "Note created. id: {}\nrevision: {}",
                                summary.id, summary.revision
                            )
                        }
                        NoteResponse::Error { error } => error_outcome(error)?,
                        _ => return Err(ToolRefusal::Unavailable),
                    }
                }
                DELETE => {
                    let id = parse_read(&request.args)?;
                    let response = self
                        .call(profile, NoteCall::Trash { id: id.clone() })
                        .await?;
                    match response {
                        NoteResponse::Error { error } => error_outcome(error)?,
                        _ => {
                            undo = Some(UndoAction::NoteDelete { id });
                            "Note moved to the trash.".to_owned()
                        }
                    }
                }
                EDIT => {
                    let edit = parse_edit(&request.args)?;
                    // A note too long to have been read whole is never rewritten
                    // from the part the model saw.
                    let current = self.get(profile, &edit.id).await?;
                    if current.markdown.len() > MAX_MARKDOWN || !current.summary.editable {
                        return Ok(ToolOutput {
                            content: TOO_LONG.to_owned(),
                            undo: None,
                        });
                    }
                    let response = self
                        .call(
                            profile,
                            NoteCall::Write {
                                request_id: fresh_request_id(),
                                id: edit.id,
                                base_revision: edit.base_revision,
                                markdown: edit.markdown,
                                settle: false,
                            },
                        )
                        .await?;
                    match response {
                        NoteResponse::Applied { summary, .. } => {
                            format!("Note saved. revision: {}", summary.revision)
                        }
                        NoteResponse::Conflict { .. } => CONFLICT.to_owned(),
                        NoteResponse::Error { error } => error_outcome(error)?,
                        _ => return Err(ToolRefusal::Unavailable),
                    }
                }
                _ => return Err(ToolRefusal::Invalid),
            };
            Ok(ToolOutput { content, undo })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    const REVISION: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn ids_and_revisions_are_checked() {
        assert_eq!(parse_read(&json!({"id": ID})), Ok(ID.to_owned()));
        for (bad, refusal) in [
            (json!({}), ToolRefusal::Argument("id")),
            (json!({"id": ""}), ToolRefusal::Argument("id")),
            (json!({"id": "x".repeat(65)}), ToolRefusal::Argument("id")),
            (json!({"id": "not-a-ulid"}), ToolRefusal::Argument("id")),
            (
                json!({"id": format!("{ID}\u{7}")}),
                ToolRefusal::Argument("id"),
            ),
            (json!({"id": ID, "extra": 1}), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_read(&bad), Err(refusal), "{bad}");
        }
        for revision in [
            "",
            "short",
            &REVISION.to_uppercase(),
            &"g".repeat(32),
            &"a".repeat(65),
        ] {
            assert_eq!(
                parse_edit(&json!({"id": ID, "base_revision": revision, "markdown": "x"})),
                Err(ToolRefusal::Argument("base_revision")),
                "{revision:?}"
            );
        }
    }

    #[test]
    fn an_edit_needs_the_revision_the_note_was_read_at() {
        assert_eq!(
            parse_edit(&json!({"id": ID, "markdown": "# T"})),
            Err(ToolRefusal::Argument("base_revision"))
        );
        let edit =
            parse_edit(&json!({"id": ID, "base_revision": REVISION, "markdown": "# T\nbody"}))
                .unwrap();
        assert_eq!(edit.base_revision, REVISION);
    }

    #[test]
    fn the_markdown_bound_is_24_kib() {
        let exactly = "a".repeat(MAX_MARKDOWN);
        assert!(parse_create(&json!({"markdown": exactly})).is_ok());
        assert_eq!(
            parse_create(&json!({"markdown": "a".repeat(MAX_MARKDOWN + 1)})),
            Err(ToolRefusal::Argument("markdown"))
        );
        // Bytes count, not characters: 12,289 two-byte characters pass the
        // character bound and fail the byte bound.
        assert_eq!(
            parse_create(&json!({"markdown": "é".repeat(MAX_MARKDOWN / 2 + 1)})),
            Err(ToolRefusal::Argument("markdown"))
        );
        for bad in [
            json!({"markdown": ""}),
            json!({"markdown": "a\u{0}b"}),
            json!({}),
            json!({"markdown": 5}),
        ] {
            assert_eq!(
                parse_create(&bad),
                Err(ToolRefusal::Argument("markdown")),
                "{bad}"
            );
        }
    }

    #[test]
    fn titles_come_from_the_first_non_empty_line() {
        assert_eq!(title_of("# Plan\nbody"), "Plan");
        assert_eq!(title_of("\n\n  ## Second  \nx"), "Second");
        assert_eq!(title_of("plain first line"), "plain first line");
        assert_eq!(title_of("###\n   \n"), "Untitled");
        assert_eq!(title_of(&"t".repeat(300)).chars().count(), 100);
    }

    #[test]
    fn a_note_service_conflict_is_a_result_the_model_can_retry_and_not_found_is_a_refusal() {
        assert_eq!(
            error_outcome(NoteError::NotFound),
            Err(ToolRefusal::NotFound)
        );
        assert_eq!(error_outcome(NoteError::Invalid), Err(ToolRefusal::Invalid));
        assert_eq!(
            error_outcome(NoteError::Unavailable),
            Err(ToolRefusal::Unavailable)
        );
        assert_eq!(
            error_outcome(NoteError::OutcomeUnknown),
            Err(ToolRefusal::Unavailable)
        );
        assert_eq!(
            error_outcome(NoteError::Capacity),
            Err(ToolRefusal::Unavailable)
        );
        assert_eq!(error_outcome(NoteError::TooLarge), Ok(TOO_LONG.to_owned()));
        assert!(CONFLICT.starts_with("The note changed since you read it."));
    }

    #[test]
    fn a_long_or_read_only_note_says_so_and_a_normal_one_starts_with_its_revision() {
        let text = read_text(REVISION, "# T\nbody", true);
        assert_eq!(text, format!("revision: {REVISION}\n# T\nbody"));
        let long = read_text(REVISION, &"x".repeat(MAX_MARKDOWN + 5), true);
        assert!(long.starts_with(&format!("revision: {REVISION}\n(cut:")));
        assert!(long.len() < MAX_MARKDOWN + 200);
        assert!(read_text(REVISION, "x", false).contains("cannot be edited"));
    }

    #[test]
    fn search_takes_an_optional_bounded_query_and_limit() {
        assert_eq!(
            parse_search(&json!({})),
            Ok(SearchArgs {
                query: String::new(),
                limit: 8
            })
        );
        assert_eq!(
            parse_search(&json!({"query": "plan", "limit": 10}))
                .unwrap()
                .limit,
            10
        );
        for (bad, refusal) in [
            (
                json!({"query": "q".repeat(201)}),
                ToolRefusal::Argument("query"),
            ),
            (json!({"limit": 0}), ToolRefusal::Argument("limit")),
            (json!({"limit": 11}), ToolRefusal::Argument("limit")),
            (json!({"query": 5}), ToolRefusal::Argument("query")),
            (json!({"extra": 1}), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_search(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn the_preview_of_a_write_shows_the_title_and_the_exact_text() {
        let preview = check(CREATE, &json!({"markdown": "# Plan\nwrite it"})).unwrap();
        assert_eq!(preview.label, "Create a note");
        assert_eq!(preview.rows, [("Title".to_owned(), "Plan".to_owned())]);
        assert_eq!(preview.body.as_deref(), Some("# Plan\nwrite it"));
        let edit = check(
            EDIT,
            &json!({"id": ID, "base_revision": REVISION, "markdown": "New"}),
        )
        .unwrap();
        assert_eq!(edit.label, "Edit a note");
        assert_eq!(edit.body.as_deref(), Some("New"));
        assert_eq!(
            check(SEARCH, &json!({})).unwrap().label,
            "Search your notes"
        );
        assert_eq!(
            check(READ, &json!({"id": ID})).unwrap().label,
            "Read a note"
        );
        assert_eq!(
            check(DELETE, &json!({"id": ID})).unwrap().label,
            "Delete a note"
        );
        assert_eq!(
            check("note_trash", &json!({"id": ID})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_change_counts_one_and_a_look_counts_none() {
        for (tool, args) in [
            (CREATE, json!({"markdown": "# Plan"})),
            (
                EDIT,
                json!({"id": ID, "base_revision": REVISION, "markdown": "New"}),
            ),
            (DELETE, json!({"id": ID})),
            (SEARCH, json!({})),
            (READ, json!({"id": ID})),
        ] {
            let risk = tool_specs()
                .into_iter()
                .find(|spec| spec.def.name == tool)
                .unwrap()
                .risk;
            let preview = check(tool, &args).unwrap();
            assert_eq!(preview.items, u32::from(!risk.is_look()), "{tool}");
        }
    }

    #[test]
    fn the_list_has_one_clean_line_per_note() {
        let rows = vec![(ID.to_owned(), "A\nB".to_owned(), "1700000000000".to_owned())];
        let text = list_text(&rows);
        assert_eq!(text, format!("{ID} | A B | 2023-11-14 22:13 UTC"));
        assert_eq!(list_text(&[]), "No notes matched.");
    }

    #[test]
    fn the_tools_carry_the_risk_classes_of_the_design() {
        let seen: Vec<_> = tool_specs()
            .iter()
            .map(|tool| (tool.def.name.clone(), tool.source, tool.risk))
            .collect();
        assert_eq!(
            seen,
            [
                (SEARCH.to_owned(), Source::Notes, Risk::ReadPrivate),
                (READ.to_owned(), Source::Notes, Risk::ReadPrivate),
                (CREATE.to_owned(), Source::Notes, Risk::Change),
                (EDIT.to_owned(), Source::Notes, Risk::Change),
                (DELETE.to_owned(), Source::Notes, Risk::Change),
            ]
        );
    }
}
