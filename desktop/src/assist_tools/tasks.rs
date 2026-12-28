//! Tasks for Ask Zephium (T-587): `tasks_list`, `task_create`, `task_edit`,
//! `task_complete` and `task_delete` (T-1406). Every call goes through the shell's resource queue, the
//! one the Tasks page uses. An edit or a completion names the revision the
//! task had when it was listed and is refused, as a result line the model can
//! act on, when the task changed since. A delete only moves the task to the
//! trash, so it can be undone.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::Manager as _;
use zephium_calendar::jiff::civil::Date;
use zephium_core::ids::ProfileId;
use zephium_core::ports::store::Store as _;
use zephium_core::resources::{
    ResourceCall, ResourceCommand, ResourceContent, ResourceDraft, ResourceError, ResourceIntent,
    ResourceResponse, ResourceSummary, TaskActor, TaskDetails, TaskField, TaskQuery, TaskStatus,
    TaskView,
};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, opt_str_arg, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview,
    ToolRefusal, ToolRequest, ToolSpec, MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::UndoAction;

use super::common::{
    feature_gate, fresh_request_id, join_bounded_within, one_line, private_now, spec,
};

const LIST: &str = "tasks_list";
const CREATE: &str = "task_create";
const EDIT: &str = "task_edit";
const COMPLETE: &str = "task_complete";
const DELETE: &str = "task_delete";
const MAX_TITLE: usize = 256;
const MAX_NOTES: usize = 2_000;
const TITLE_CHARS: usize = 100;
const WAIT: Duration = Duration::from_secs(8);
/// Most tasks the store gives in one list call (`ResourceCall::validate` takes 1 to 100).
const SOURCE_MAX_LIST: u16 = 100;
/// The line after a list with tasks left out. `tasks_list` has no argument to
/// page with, so the line names none.
const MORE_LINE: &str = "(there are more; ask for the next ones)";
const MAY_BE_MORE_LINE: &str = "(there may be more)";
/// What the model reads when the task changed under it.
const CONFLICT: &str = "The task changed since you listed it. List it again.";

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "personal_find",
        action: "tasks",
        inner: "tasks_list",
        outside: false,
    },
    Row {
        group: "personal_change",
        action: "create_task",
        inner: "task_create",
        outside: false,
    },
    Row {
        group: "personal_change",
        action: "edit_task",
        inner: "task_edit",
        outside: false,
    },
    Row {
        group: "personal_change",
        action: "complete_task",
        inner: "task_complete",
        outside: false,
    },
    Row {
        group: "personal_change",
        action: "delete_task",
        inner: "task_delete",
        outside: false,
    },
];

pub(crate) struct TasksTools {
    app: tauri::AppHandle,
    store: Arc<zephium_store::SqliteStore>,
}

impl TasksTools {
    pub(crate) fn new(app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { app, store }
    }
}

// -- pure parts --------------------------------------------------------------

/// A strict `YYYY-MM-DD` that is a real date.
fn date_ok(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
        && text.parse::<Date>().is_ok()
}

fn due_arg(args: &Value) -> Result<Option<String>, ToolRefusal> {
    let due = opt_str_arg(args, "due", 10).map_err(|_| ToolRefusal::Argument("due"))?;
    match due {
        Some(date) if !date_ok(&date) => Err(ToolRefusal::Argument("due")),
        other => Ok(other),
    }
}

fn id_arg(args: &Value, key: &'static str) -> Result<String, ToolRefusal> {
    let id = str_arg(args, key, 64).ok_or(ToolRefusal::Argument(key))?;
    zephium_core::resources::valid_id(&id)
        .then_some(id)
        .ok_or(ToolRefusal::Argument(key))
}

fn revision_arg(args: &Value) -> Result<String, ToolRefusal> {
    let revision =
        str_arg(args, "expected_revision", 32).ok_or(ToolRefusal::Argument("expected_revision"))?;
    zephium_core::resources::revision(&revision)
        .is_some()
        .then_some(revision)
        .ok_or(ToolRefusal::Argument("expected_revision"))
}

/// A title on one line, 1 to 256 characters.
fn title_arg(args: &Value) -> Result<Option<String>, ToolRefusal> {
    match args.get("title") {
        None | Some(Value::Null) => Ok(None),
        Some(_) => {
            let title = one_line(
                &str_arg(args, "title", MAX_TITLE).ok_or(ToolRefusal::Argument("title"))?,
                MAX_TITLE,
            );
            (!title.is_empty())
                .then_some(Some(title))
                .ok_or(ToolRefusal::Argument("title"))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ListArgs {
    view: TaskView,
    search: String,
    limit: u16,
}

fn parse_list(args: &Value) -> Result<ListArgs, ToolRefusal> {
    if !only_keys(args, &["view", "search", "limit"]) {
        return Err(ToolRefusal::Invalid);
    }
    let view = match args.get("view") {
        None | Some(Value::Null) => TaskView::All,
        Some(Value::String(view)) => match view.as_str() {
            "all" => TaskView::All,
            "today" => TaskView::Today,
            "upcoming" => TaskView::Upcoming,
            _ => return Err(ToolRefusal::Argument("view")),
        },
        Some(_) => return Err(ToolRefusal::Argument("view")),
    };
    let search = opt_str_arg(args, "search", 200)
        .map_err(|_| ToolRefusal::Argument("search"))?
        .unwrap_or_default();
    let limit = match args.get("limit") {
        None | Some(Value::Null) => 15,
        Some(_) => uint_arg(args, "limit", 1, 30).ok_or(ToolRefusal::Argument("limit"))?,
    };
    Ok(ListArgs {
        view,
        search,
        limit: u16::try_from(limit).map_err(|_| ToolRefusal::Argument("limit"))?,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CreateArgs {
    title: String,
    due: Option<String>,
    list: Option<String>,
}

fn parse_create(args: &Value) -> Result<CreateArgs, ToolRefusal> {
    if !only_keys(args, &["title", "due", "list"]) {
        return Err(ToolRefusal::Invalid);
    }
    let list = match args.get("list") {
        None | Some(Value::Null) => None,
        Some(_) => Some(id_arg(args, "list")?),
    };
    Ok(CreateArgs {
        title: title_arg(args)?.ok_or(ToolRefusal::Argument("title"))?,
        due: due_arg(args)?,
        list,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct EditArgs {
    id: String,
    revision: String,
    title: Option<String>,
    due: Option<String>,
    notes: Option<String>,
}

fn parse_edit(args: &Value) -> Result<EditArgs, ToolRefusal> {
    if !only_keys(args, &["id", "expected_revision", "title", "due", "notes"]) {
        return Err(ToolRefusal::Invalid);
    }
    let edit = EditArgs {
        id: id_arg(args, "id")?,
        revision: revision_arg(args)?,
        title: title_arg(args)?,
        due: due_arg(args)?,
        notes: opt_str_arg(args, "notes", MAX_NOTES).map_err(|_| ToolRefusal::Argument("notes"))?,
    };
    // At least one change.
    if edit.title.is_none() && edit.due.is_none() && edit.notes.is_none() {
        return Err(ToolRefusal::Invalid);
    }
    Ok(edit)
}

fn parse_complete(args: &Value) -> Result<(String, String), ToolRefusal> {
    if !only_keys(args, &["id", "expected_revision"]) {
        return Err(ToolRefusal::Invalid);
    }
    Ok((id_arg(args, "id")?, revision_arg(args)?))
}

/// The new task as the store takes it: open, owned by the person, in the inbox
/// when it has neither a list nor a day.
fn create_draft(args: &CreateArgs) -> ResourceDraft {
    ResourceDraft {
        title: args.title.clone(),
        pinned: false,
        related: Vec::new(),
        content: ResourceContent::Task {
            details: TaskDetails {
                inbox: args.list.is_none() && args.due.is_none(),
                list: args.list.clone(),
                ..TaskDetails::default()
            },
            description: String::new(),
            completed: false,
            due_date: args.due.clone(),
            due_time: None,
            status: TaskStatus::Open,
            assignee: TaskActor::User,
            origin: TaskActor::User,
            context: None,
            sort_key: None,
            work: None,
        },
    }
}

/// The fields an edit writes, onto the task as it is now.
fn edit_fields(edit: &EditArgs) -> Vec<TaskField> {
    let mut set = Vec::new();
    if let Some(title) = &edit.title {
        set.push(TaskField::Title {
            value: title.clone(),
        });
    }
    if let Some(date) = &edit.due {
        set.push(TaskField::Schedule {
            date: Some(date.clone()),
            time: None,
        });
    }
    if let Some(notes) = &edit.notes {
        set.push(TaskField::Description {
            value: notes.clone(),
        });
    }
    set
}

/// `<id> | <title> | <due or none> | <revision>`.
fn task_line(task: &ResourceSummary) -> String {
    format!(
        "{} | {} | {} | {}",
        task.id,
        one_line(&task.title, TITLE_CHARS),
        task.due_date.as_deref().unwrap_or("none"),
        task.revision
    )
}

/// The rows to ask the store for: one more than the limit, but never more than it takes.
fn rows_asked(limit: u16) -> u16 {
    limit.saturating_add(1).min(SOURCE_MAX_LIST)
}

/// What follows the rows shown, when tasks are left out of the list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Ending {
    /// One task more than the limit came.
    More,
    /// The store could not be asked for one task more and gave all it could.
    MayBeMore,
}

/// `rows` came for `asked` rows; `limit` of them are shown. `None` when the list
/// is complete.
fn ending(rows: usize, limit: usize, asked: usize) -> Option<Ending> {
    if rows > limit {
        Some(Ending::More)
    } else if asked <= limit && rows == asked {
        Some(Ending::MayBeMore)
    } else {
        None
    }
}

/// The tasks shown, then the line that ends them when tasks follow. The room for
/// that line is kept back before the rows are joined.
fn list_text(tasks: &[ResourceSummary], limit: usize, asked: usize) -> String {
    if tasks.is_empty() {
        return "No tasks.".to_owned();
    }
    let closing = ending(tasks.len(), limit, asked).map(|ending| match ending {
        Ending::More => MORE_LINE,
        Ending::MayBeMore => MAY_BE_MORE_LINE,
    });
    let room = MAX_RESULT_BYTES - closing.map_or(0, |line| line.len() + 1);
    let lines: Vec<String> = tasks.iter().take(limit).map(task_line).collect();
    let rows = join_bounded_within(&lines, room);
    match closing {
        Some(line) => format!("{rows}\n{line}"),
        None => rows,
    }
}

/// What a resource error means to the model: a refusal of the call, or the
/// conflict line it can act on.
fn error_outcome(error: ResourceError) -> Result<String, ToolRefusal> {
    match error {
        ResourceError::Conflict => Ok(CONFLICT.to_owned()),
        ResourceError::NotFound => Err(ToolRefusal::NotFound),
        ResourceError::Invalid => Err(ToolRefusal::Invalid),
        _ => Err(ToolRefusal::Unavailable),
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let id =
        json!({"type": "string", "maxLength": 64, "description": "A task id from tasks_list."});
    let revision = json!({"type": "string", "maxLength": 32, "description": "The revision tasks_list printed for this task."});
    let date = json!({"type": "string", "maxLength": 10, "description": "YYYY-MM-DD"});
    vec![
        spec(
            LIST,
            "List the person's tasks. One per line as: id | title | due | revision.",
            json!({
                "view": {"type": "string", "enum": ["all", "today", "upcoming"]},
                "search": {"type": "string", "maxLength": 200},
                "limit": {"type": "integer", "minimum": 1, "maximum": 30}
            }),
            &[],
            Source::Tasks,
            Risk::ReadPrivate,
        ),
        spec(
            CREATE,
            "Add a task to the person's tasks, with an optional due date.",
            json!({
                "title": {"type": "string", "maxLength": MAX_TITLE},
                "due": date.clone(),
                "list": {"type": "string", "maxLength": 64, "description": "A task list id."}
            }),
            &["title"],
            Source::Tasks,
            Risk::Change,
        ),
        spec(
            EDIT,
            "Change a task's title, due date or notes. Give the revision tasks_list printed; the edit is refused if the task changed since.",
            json!({
                "id": id.clone(),
                "expected_revision": revision.clone(),
                "title": {"type": "string", "maxLength": MAX_TITLE},
                "due": date,
                "notes": {"type": "string", "maxLength": MAX_NOTES}
            }),
            &["id", "expected_revision"],
            Source::Tasks,
            Risk::Change,
        ),
        spec(
            COMPLETE,
            "Mark a task done. Give the revision tasks_list printed.",
            json!({"id": id.clone(), "expected_revision": revision.clone()}),
            &["id", "expected_revision"],
            Source::Tasks,
            Risk::Change,
        ),
        spec(
            DELETE,
            "Delete a task. It goes to the trash, and the person can undo it. Give the revision tasks_list printed.",
            json!({"id": id, "expected_revision": revision}),
            &["id", "expected_revision"],
            Source::Tasks,
            Risk::Change,
        ),
    ]
}

/// Validates a call and describes it. No gate, no shell.
pub(super) fn check(tool: &str, args: &Value) -> Result<ToolPreview, ToolRefusal> {
    let mut preview = ToolPreview::default();
    match tool {
        LIST => {
            parse_list(args)?;
            preview.label = "List your tasks".to_owned();
        }
        CREATE => {
            let create = parse_create(args)?;
            preview.label = "Add a task".to_owned();
            preview.items = 1;
            preview.rows = vec![
                ("Title".to_owned(), create.title),
                (
                    "Due".to_owned(),
                    create.due.unwrap_or_else(|| "none".to_owned()),
                ),
            ];
        }
        EDIT => {
            let edit = parse_edit(args)?;
            preview.label = "Change a task".to_owned();
            preview.items = 1;
            if let Some(title) = edit.title {
                preview.rows.push(("Title".to_owned(), title));
            }
            if let Some(due) = edit.due {
                preview.rows.push(("Due".to_owned(), due));
            }
        }
        COMPLETE => {
            parse_complete(args)?;
            preview.label = "Mark a task done".to_owned();
            preview.items = 1;
        }
        DELETE => {
            parse_complete(args)?;
            preview.label = "Delete a task".to_owned();
            preview.items = 1;
        }
        _ => return Err(ToolRefusal::Invalid),
    }
    Ok(preview)
}

// -- the shell ---------------------------------------------------------------

impl TasksTools {
    fn gate(&self) -> Result<(), ToolRefusal> {
        private_now()?;
        feature_gate(zephium_core::preferences::feature_enabled(
            |key| self.store.app_setting(key),
            "tasks",
        ))
    }

    async fn call(
        &self,
        profile: ProfileId,
        call: ResourceCall,
    ) -> Result<ResourceResponse, ToolRefusal> {
        if !call.validate() {
            return Err(ToolRefusal::Invalid);
        }
        let shell = self.app.state::<zephium_app::Handle>().inner().clone();
        let receiver = shell.resource_call(profile, call);
        let reply = tokio::task::spawn_blocking(move || receiver.recv_timeout(WAIT))
            .await
            .map_err(|_| ToolRefusal::Unavailable)?
            .map_err(|_| ToolRefusal::Unavailable)?;
        match (&reply.profile, &reply.response) {
            (Some(owner), _) if *owner == profile.to_string() => Ok(reply.response),
            (None, ResourceResponse::Error { .. }) => Ok(reply.response),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    fn command(intent: ResourceIntent) -> ResourceCall {
        ResourceCall::Mutate {
            command: Box::new(ResourceCommand {
                version: 1,
                request_id: fresh_request_id(),
                intent,
            }),
        }
    }

    /// The task's current revision, or why it cannot be had.
    async fn current_revision(&self, profile: ProfileId, id: &str) -> Result<String, ToolRefusal> {
        match self
            .call(profile, ResourceCall::Get { id: id.to_owned() })
            .await?
        {
            ResourceResponse::Record { record }
                if !record.trashed
                    && matches!(record.draft.content, ResourceContent::Task { .. }) =>
            {
                Ok(record.revision)
            }
            ResourceResponse::Record { .. } => Err(ToolRefusal::NotFound),
            ResourceResponse::Error { error } => Err(match error {
                ResourceError::NotFound => ToolRefusal::NotFound,
                _ => ToolRefusal::Unavailable,
            }),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    /// Writes `set` onto the task when it still has `expected`; otherwise the
    /// conflict line.
    async fn update(
        &self,
        profile: ProfileId,
        id: String,
        expected: &str,
        set: Vec<TaskField>,
        done: &str,
    ) -> Result<String, ToolRefusal> {
        if self.current_revision(profile, &id).await? != expected {
            return Ok(CONFLICT.to_owned());
        }
        match self
            .call(
                profile,
                Self::command(ResourceIntent::UpdateTask {
                    id,
                    set,
                    expect: Vec::new(),
                }),
            )
            .await?
        {
            ResourceResponse::Applied { record, .. } => {
                Ok(format!("{done} revision: {}", record.revision))
            }
            ResourceResponse::Error { error } => error_outcome(error),
            _ => Err(ToolRefusal::Unavailable),
        }
    }
}

impl AppTools for TasksTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            check(&request.name, &request.args)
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
                LIST => {
                    let args = parse_list(&request.args)?;
                    let asked = rows_asked(args.limit);
                    let today = zephium_calendar::jiff::Timestamp::now()
                        .to_zoned(zephium_calendar::tz::viewer_zone())
                        .strftime("%Y-%m-%d")
                        .to_string();
                    let response = self
                        .call(
                            profile,
                            ResourceCall::ListTasks {
                                query: TaskQuery {
                                    list: None,
                                    view: args.view,
                                    today,
                                    search: args.search,
                                    after: None,
                                    limit: asked,
                                },
                            },
                        )
                        .await?;
                    match response {
                        ResourceResponse::TaskPage { items, .. } => {
                            list_text(&items, usize::from(args.limit), usize::from(asked))
                        }
                        ResourceResponse::Error { error } => error_outcome(error)?,
                        _ => return Err(ToolRefusal::Unavailable),
                    }
                }
                CREATE => {
                    let args = parse_create(&request.args)?;
                    let draft = create_draft(&args);
                    if !draft.validate() {
                        return Err(ToolRefusal::Invalid);
                    }
                    match self
                        .call(profile, Self::command(ResourceIntent::Create { draft }))
                        .await?
                    {
                        ResourceResponse::Applied { record, .. } => {
                            undo = Some(UndoAction::TaskCreate {
                                id: record.id.to_string(),
                            });
                            format!(
                                "Task added. id: {}\nrevision: {}",
                                record.id, record.revision
                            )
                        }
                        ResourceResponse::Error { error } => error_outcome(error)?,
                        _ => return Err(ToolRefusal::Unavailable),
                    }
                }
                EDIT => {
                    let edit = parse_edit(&request.args)?;
                    let set = edit_fields(&edit);
                    self.update(profile, edit.id, &edit.revision, set, "Task changed.")
                        .await?
                }
                COMPLETE => {
                    let (id, revision) = parse_complete(&request.args)?;
                    self.update(
                        profile,
                        id,
                        &revision,
                        vec![TaskField::Status {
                            value: TaskStatus::Done,
                        }],
                        "Task marked done.",
                    )
                    .await?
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

    #[test]
    fn dates_must_be_real_calendar_days() {
        for ok in ["2026-12-31", "2028-02-29"] {
            assert!(date_ok(ok), "{ok}");
        }
        for bad in [
            "2026-02-30",
            "2026-13-01",
            "2026-12-32",
            "2027-02-29",
            "2026-1-1",
            "20261201",
            "2026-12-01T09:00",
            "tomorrow",
            "",
        ] {
            assert!(!date_ok(bad), "{bad}");
        }
        assert_eq!(
            parse_create(&json!({"title": "x", "due": "2026-02-30"})),
            Err(ToolRefusal::Argument("due"))
        );
    }

    #[test]
    fn titles_are_bounded_to_256_characters_and_one_line() {
        assert!(parse_create(&json!({"title": "t".repeat(256)})).is_ok());
        for (bad, refusal) in [
            (
                json!({"title": "t".repeat(257)}),
                ToolRefusal::Argument("title"),
            ),
            (json!({"title": ""}), ToolRefusal::Argument("title")),
            (json!({"title": "   "}), ToolRefusal::Argument("title")),
            (json!({}), ToolRefusal::Argument("title")),
            (json!({"title": 5}), ToolRefusal::Argument("title")),
            (json!({"title": "x", "extra": 1}), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_create(&bad), Err(refusal), "{bad}");
        }
        assert_eq!(
            parse_create(&json!({"title": "a\nb"})).unwrap().title,
            "a b"
        );
    }

    #[test]
    fn an_edit_needs_an_id_a_revision_and_at_least_one_change() {
        let base = json!({"id": ID, "expected_revision": "7"});
        assert_eq!(parse_edit(&base), Err(ToolRefusal::Invalid), "no change");
        let mut with_title = base.clone();
        with_title["title"] = json!("New");
        assert!(parse_edit(&with_title).is_ok());
        for change in [json!({"due": "2026-12-24"}), json!({"notes": "details"})] {
            let mut args = base.clone();
            args[change.as_object().unwrap().keys().next().unwrap().as_str()] =
                change.as_object().unwrap().values().next().unwrap().clone();
            assert!(parse_edit(&args).is_ok(), "{args}");
        }
        for (bad, refusal) in [
            (
                json!({"id": "nope", "expected_revision": "7", "title": "x"}),
                ToolRefusal::Argument("id"),
            ),
            (
                json!({"id": ID, "title": "x"}),
                ToolRefusal::Argument("expected_revision"),
            ),
            (
                json!({"id": ID, "expected_revision": "0", "title": "x"}),
                ToolRefusal::Argument("expected_revision"),
            ),
            (
                json!({"id": ID, "expected_revision": "07", "title": "x"}),
                ToolRefusal::Argument("expected_revision"),
            ),
            (
                json!({"id": ID, "expected_revision": "-1", "title": "x"}),
                ToolRefusal::Argument("expected_revision"),
            ),
            (
                json!({"id": ID, "expected_revision": "7", "notes": "n".repeat(2_001)}),
                ToolRefusal::Argument("notes"),
            ),
            (
                json!({"id": ID, "expected_revision": "7", "title": "x", "completed": true}),
                ToolRefusal::Invalid,
            ),
        ] {
            assert_eq!(parse_edit(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn list_limits_and_views_are_bounded() {
        assert_eq!(
            parse_list(&json!({})),
            Ok(ListArgs {
                view: TaskView::All,
                search: String::new(),
                limit: 15
            })
        );
        assert_eq!(
            parse_list(&json!({"view": "today", "limit": 30}))
                .unwrap()
                .limit,
            30
        );
        for (bad, refusal) in [
            (json!({"limit": 0}), ToolRefusal::Argument("limit")),
            (json!({"limit": 31}), ToolRefusal::Argument("limit")),
            (json!({"view": "trash"}), ToolRefusal::Argument("view")),
            (json!({"view": "completed"}), ToolRefusal::Argument("view")),
            (
                json!({"search": "s".repeat(201)}),
                ToolRefusal::Argument("search"),
            ),
            (json!({"extra": 1}), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_list(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn a_created_task_is_a_valid_open_task_of_the_person() {
        let plain = create_draft(&parse_create(&json!({"title": "Buy milk"})).unwrap());
        assert!(plain.validate());
        let ResourceContent::Task {
            details,
            completed,
            status,
            assignee,
            ..
        } = &plain.content
        else {
            panic!("a task");
        };
        assert!(details.inbox && !completed);
        assert_eq!((*status, *assignee), (TaskStatus::Open, TaskActor::User));
        let planned =
            create_draft(&parse_create(&json!({"title": "Pay", "due": "2026-12-24"})).unwrap());
        assert!(planned.validate());
        let ResourceContent::Task {
            details, due_date, ..
        } = &planned.content
        else {
            panic!("a task");
        };
        assert!(!details.inbox);
        assert_eq!(due_date.as_deref(), Some("2026-12-24"));
        let listed = create_draft(&parse_create(&json!({"title": "x", "list": ID})).unwrap());
        assert!(listed.validate());
    }

    #[test]
    fn an_edit_writes_only_the_fields_that_were_given() {
        let edit = parse_edit(
            &json!({"id": ID, "expected_revision": "3", "title": "T", "due": "2026-12-24"}),
        )
        .unwrap();
        assert_eq!(
            edit_fields(&edit),
            vec![
                TaskField::Title { value: "T".into() },
                TaskField::Schedule {
                    date: Some("2026-12-24".into()),
                    time: None
                },
            ]
        );
        let notes = parse_edit(&json!({"id": ID, "expected_revision": "3", "notes": "n"})).unwrap();
        assert_eq!(
            edit_fields(&notes),
            vec![TaskField::Description { value: "n".into() }]
        );
    }

    #[test]
    fn a_conflict_is_a_result_the_model_can_retry_and_other_errors_are_refusals() {
        assert_eq!(
            error_outcome(ResourceError::Conflict),
            Ok(CONFLICT.to_owned())
        );
        assert_eq!(
            error_outcome(ResourceError::NotFound),
            Err(ToolRefusal::NotFound)
        );
        assert_eq!(
            error_outcome(ResourceError::Invalid),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            error_outcome(ResourceError::Unavailable),
            Err(ToolRefusal::Unavailable)
        );
        assert_eq!(
            error_outcome(ResourceError::Capacity),
            Err(ToolRefusal::Unavailable)
        );
        assert_eq!(
            error_outcome(ResourceError::OutcomeUnknown),
            Err(ToolRefusal::Unavailable)
        );
        assert_eq!(
            CONFLICT,
            "The task changed since you listed it. List it again."
        );
    }

    #[test]
    fn a_task_line_has_id_title_due_and_revision_on_one_line() {
        let summary = ResourceSummary {
            id: ID.to_owned(),
            revision: "4".to_owned(),
            title: "Pay\nrent".to_owned(),
            pinned: false,
            updated_at: "0".to_owned(),
            completed: Some(false),
            due_date: None,
            due_time: None,
            status: None,
            assignee: None,
            origin: None,
            context: None,
            sort_key: None,
            work: None,
        };
        assert_eq!(task_line(&summary), format!("{ID} | Pay rent | none | 4"));
        assert_eq!(list_text(&[], 5, 6), "No tasks.");
        // Three tasks and the closing line.
        assert_eq!(list_text(&vec![summary; 9], 3, 4).lines().count(), 4);
    }

    /// A task with the given title, due on no day.
    fn task(title: &str) -> ResourceSummary {
        ResourceSummary {
            id: ID.to_owned(),
            revision: "4".to_owned(),
            title: title.to_owned(),
            pinned: false,
            updated_at: "0".to_owned(),
            completed: Some(false),
            due_date: None,
            due_time: None,
            status: None,
            assignee: None,
            origin: None,
            context: None,
            sort_key: None,
            work: None,
        }
    }

    #[test]
    fn a_list_of_fewer_tasks_or_exactly_the_limit_has_no_closing_line() {
        let two = vec![task("a"), task("b")];
        assert_eq!(
            list_text(&two, 5, 6),
            format!("{}\n{}", task_line(&two[0]), task_line(&two[1]))
        );
        let three = vec![task("a"), task("b"), task("c")];
        let text = list_text(&three, 3, 4);
        assert_eq!(text.lines().count(), 3);
        assert!(!text.contains("(there"), "{text}");
    }

    #[test]
    fn one_task_more_than_the_limit_shows_the_limit_and_says_there_are_more() {
        let four = vec![task("a"), task("b"), task("c"), task("d")];
        let shown: Vec<String> = four[..3].iter().map(task_line).collect();
        assert_eq!(
            list_text(&four, 3, 4),
            format!("{}\n{}\n{}\n{MORE_LINE}", shown[0], shown[1], shown[2])
        );
    }

    #[test]
    fn a_store_that_could_not_give_one_more_and_gave_all_it_could_says_there_may_be_more() {
        let three = vec![task("a"), task("b"), task("c")];
        assert!(list_text(&three, 3, 3).ends_with("\n(there may be more)"));
        assert_eq!(rows_asked(30), 31);
        assert_eq!(rows_asked(100), SOURCE_MAX_LIST);
    }

    #[test]
    fn a_full_list_with_the_closing_line_stays_within_the_result_bound() {
        // Titles are cut to 100 characters; 100 shown plus the closing line fit.
        let many: Vec<ResourceSummary> = (0..101).map(|_| task(&"t".repeat(300))).collect();
        let text = list_text(&many, 100, 101);
        assert!(text.len() <= MAX_RESULT_BYTES);
        assert_eq!(text.lines().count(), 101);
        assert!(text.ends_with(MORE_LINE));
    }

    #[test]
    fn previews_show_title_and_due_and_nothing_clears_all_tasks() {
        let create = check(CREATE, &json!({"title": "Pay", "due": "2026-12-24"})).unwrap();
        assert_eq!(create.label, "Add a task");
        assert_eq!(
            create.rows,
            [
                ("Title".to_owned(), "Pay".to_owned()),
                ("Due".to_owned(), "2026-12-24".to_owned())
            ]
        );
        assert_eq!(check(LIST, &json!({})).unwrap().label, "List your tasks");
        assert_eq!(
            check(COMPLETE, &json!({"id": ID, "expected_revision": "2"}))
                .unwrap()
                .label,
            "Mark a task done"
        );
        assert_eq!(
            check(
                EDIT,
                &json!({"id": ID, "expected_revision": "2", "title": "N"})
            )
            .unwrap()
            .label,
            "Change a task"
        );
        assert_eq!(
            check(DELETE, &json!({"id": ID, "expected_revision": "2"}))
                .unwrap()
                .label,
            "Delete a task"
        );
        for name in ["task_trash", "tasks_clear"] {
            assert_eq!(check(name, &json!({})), Err(ToolRefusal::Invalid));
        }
    }

    #[test]
    fn a_change_counts_one_and_a_look_counts_none() {
        for (tool, args) in [
            (LIST, json!({})),
            (CREATE, json!({"title": "Pay"})),
            (
                EDIT,
                json!({"id": ID, "expected_revision": "2", "title": "N"}),
            ),
            (COMPLETE, json!({"id": ID, "expected_revision": "2"})),
            (DELETE, json!({"id": ID, "expected_revision": "2"})),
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
    fn the_tools_carry_the_risk_classes_of_the_design() {
        let seen: Vec<_> = tool_specs()
            .iter()
            .map(|tool| (tool.def.name.clone(), tool.source, tool.risk))
            .collect();
        assert_eq!(
            seen,
            [
                (LIST.to_owned(), Source::Tasks, Risk::ReadPrivate),
                (CREATE.to_owned(), Source::Tasks, Risk::Change),
                (EDIT.to_owned(), Source::Tasks, Risk::Change),
                (COMPLETE.to_owned(), Source::Tasks, Risk::Change),
                (DELETE.to_owned(), Source::Tasks, Risk::Change),
            ]
        );
    }
}
