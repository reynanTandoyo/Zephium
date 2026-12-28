//! Bookmark folders and the reading list for Ask Zephium (`docs/fork-ai-tools.md`):
//! `bookmarks_list`, `bookmark_folder_create`, `bookmark_rename`, `bookmark_move`
//! and `bookmark_folder_delete`, and `reading_list`, `reading_list_add`,
//! `reading_list_read` and `reading_list_remove`. The search, add and remove of a
//! link stay in `data.rs`. A folder delete always asks, because nothing puts the
//! folder back, and a move is checked up front, so a refusal never leaves a
//! half-moved tree unexplained. The reading list calls go through the same shell
//! path as its window (`reading_list_commands.rs`).

use std::sync::Arc;

use serde_json::{json, Value};
use zephium_core::bookmarks::{
    BookmarkEntry, BookmarkFailure, BookmarkNode, BookmarkReply, BookmarkRequest,
};
use zephium_core::ids::ProfileId;
use zephium_core::ports::store::Store as _;
use zephium_core::reading_list::{MAX_READING_LIST_TITLE_BYTES, MAX_READING_LIST_URL_BYTES};
use zephium_ipc::{ReadingListCall, ReadingListError, ReadingListItemView, ReadingListResponse};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::UndoAction;

use super::common::{join_bounded, no_arguments, one_line, private_now, spec};
use super::data::bookmark_line;
use crate::reading_list_commands::reading_list_request;

const BOOKMARKS_LIST: &str = "bookmarks_list";
const FOLDER_CREATE: &str = "bookmark_folder_create";
const RENAME: &str = "bookmark_rename";
const MOVE: &str = "bookmark_move";
const FOLDER_DELETE: &str = "bookmark_folder_delete";
const READING_LIST: &str = "reading_list";
const READING_LIST_ADD: &str = "reading_list_add";
const READING_LIST_READ: &str = "reading_list_read";
const READING_LIST_REMOVE: &str = "reading_list_remove";
/// Longest name of a bookmark or folder, in characters.
const MAX_NAME: usize = 200;
/// Most bookmarks or folders one move call moves.
const MAX_MOVE: usize = 50;
/// Longest title in a line or a card row, in characters.
const TITLE_CHARS: usize = 100;
/// Longest address to add to the reading list, in characters: at most four
/// bytes each, so it always fits the store's byte bound.
const MAX_ADD_URL: usize = MAX_READING_LIST_URL_BYTES / 4;
/// Longest title to add to the reading list, in characters, within the store's
/// byte bound for the same reason.
const MAX_ADD_TITLE: usize = MAX_READING_LIST_TITLE_BYTES / 4;
/// Most lines one reading list call lists; the rest is counted in a last line.
const MAX_LISTED: usize = 50;

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "saved_find",
        action: "bookmarks_list",
        inner: BOOKMARKS_LIST,
        outside: true,
    },
    Row {
        group: "saved_change",
        action: "bookmark_folder",
        inner: FOLDER_CREATE,
        outside: true,
    },
    Row {
        group: "saved_change",
        action: "rename_bookmark",
        inner: RENAME,
        outside: true,
    },
    Row {
        group: "saved_change",
        action: "move_bookmarks",
        inner: MOVE,
        outside: true,
    },
    Row {
        group: "browser_delete",
        action: "bookmark_folder",
        inner: FOLDER_DELETE,
        outside: true,
    },
    Row {
        group: "saved_find",
        action: "reading_list",
        inner: READING_LIST,
        outside: true,
    },
    Row {
        group: "saved_change",
        action: "read_later",
        inner: READING_LIST_ADD,
        outside: true,
    },
    Row {
        group: "saved_change",
        action: "mark_read_later",
        inner: READING_LIST_READ,
        outside: true,
    },
    Row {
        group: "saved_change",
        action: "remove_read_later",
        inner: READING_LIST_REMOVE,
        outside: true,
    },
];

/// One bookmark request on a blocking thread. The bookmark tools of `data.rs`
/// and of this file both go through it.
pub(super) async fn bookmark_request(
    store: Arc<zephium_store::SqliteStore>,
    profile: ProfileId,
    request: BookmarkRequest,
) -> Result<BookmarkReply, ToolRefusal> {
    tokio::task::spawn_blocking(move || store.bookmarks(profile, request))
        .await
        .map_err(|_| ToolRefusal::Unavailable)
}

pub(crate) struct SavedTools {
    app: tauri::AppHandle,
    store: Arc<zephium_store::SqliteStore>,
}

impl SavedTools {
    /// The bookmarks use the store; the reading list uses the shell through the
    /// app handle, as its window does.
    pub(crate) fn new(app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { app, store }
    }
}

// -- pure parts --------------------------------------------------------------

#[derive(Clone, Debug, Eq, PartialEq)]
struct CreateArgs {
    name: String,
    parent: Option<i64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct RenameArgs {
    id: i64,
    name: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct MoveArgs {
    ids: Vec<i64>,
    folder: Option<i64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ReadingAddArgs {
    url: String,
    /// The host of the address, without a leading `www.`.
    host: String,
    /// The title as given, or the host when none is given.
    title: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ReadArgs {
    id: i64,
    read: bool,
}

/// A name of 1 to 200 characters, one line of text.
fn name_arg(args: &Value) -> Result<String, ToolRefusal> {
    str_arg(args, "name", MAX_NAME).ok_or(ToolRefusal::Argument("name"))
}

/// The id at `key`, from 1 up.
fn id_arg(args: &Value, key: &'static str) -> Result<i64, ToolRefusal> {
    let number = uint_arg(args, key, 1, i64::MAX as u64).ok_or(ToolRefusal::Argument(key))?;
    i64::try_from(number).map_err(|_| ToolRefusal::Argument(key))
}

/// The folder at `key`, where 0 is the top level and gives `None`.
fn place_arg(args: &Value, key: &'static str) -> Result<Option<i64>, ToolRefusal> {
    let number = uint_arg(args, key, 0, i64::MAX as u64).ok_or(ToolRefusal::Argument(key))?;
    if number == 0 {
        return Ok(None);
    }
    Ok(Some(
        i64::try_from(number).map_err(|_| ToolRefusal::Argument(key))?,
    ))
}

/// Like [`place_arg`] for an optional folder: absent or `null` is the top level.
fn optional_place_arg(args: &Value, key: &'static str) -> Result<Option<i64>, ToolRefusal> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => place_arg(args, key),
    }
}

fn parse_list(args: &Value) -> Result<Option<i64>, ToolRefusal> {
    if !only_keys(args, &["folder"]) && !no_arguments(args) {
        return Err(ToolRefusal::Invalid);
    }
    optional_place_arg(args, "folder")
}

fn parse_create(args: &Value) -> Result<CreateArgs, ToolRefusal> {
    if !only_keys(args, &["name", "parent"]) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(CreateArgs {
        name: name_arg(args)?,
        parent: optional_place_arg(args, "parent")?,
    })
}

fn parse_rename(args: &Value) -> Result<RenameArgs, ToolRefusal> {
    if !only_keys(args, &["id", "name"]) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(RenameArgs {
        id: id_arg(args, "id")?,
        name: name_arg(args)?,
    })
}

/// One to 50 distinct ids, then the folder they go into.
fn parse_move(args: &Value) -> Result<MoveArgs, ToolRefusal> {
    if !only_keys(args, &["ids", "folder"]) {
        return Err(ToolRefusal::Invalid);
    }
    let list = args
        .get("ids")
        .and_then(Value::as_array)
        .ok_or(ToolRefusal::Argument("ids"))?;
    if list.is_empty() || list.len() > MAX_MOVE {
        return Err(ToolRefusal::Argument("ids"));
    }
    let mut ids: Vec<i64> = Vec::with_capacity(list.len());
    for value in list {
        let number = value
            .as_u64()
            .filter(|number| (1..=i64::MAX as u64).contains(number))
            .ok_or(ToolRefusal::Argument("ids"))?;
        let id = i64::try_from(number).map_err(|_| ToolRefusal::Argument("ids"))?;
        if ids.contains(&id) {
            return Err(ToolRefusal::Argument("ids"));
        }
        ids.push(id);
    }
    Ok(MoveArgs {
        ids,
        folder: place_arg(args, "folder")?,
    })
}

fn parse_folder_delete(args: &Value) -> Result<i64, ToolRefusal> {
    if !only_keys(args, &["id"]) {
        return Err(ToolRefusal::Invalid);
    }
    id_arg(args, "id")
}

/// `unread_only` when given (`true` or `false`), else false; no arguments is fine.
fn parse_reading_list(args: &Value) -> Result<bool, ToolRefusal> {
    if !only_keys(args, &["unread_only"]) && !no_arguments(args) {
        return Err(ToolRefusal::Invalid);
    }
    match args.get("unread_only") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(unread_only)) => Ok(*unread_only),
        Some(_) => Err(ToolRefusal::Argument("unread_only")),
    }
}

/// The address and host of an http or https page the reading list keeps.
/// Anything else, such as `javascript:` or `ftp:`, is refused.
fn reading_address(raw: &str) -> Option<(String, String)> {
    let url = zephium_core::navigation::web_address(raw)?;
    if !matches!(url.scheme(), "http" | "https") || !zephium_core::navigation::is_allowed(&url) {
        return None;
    }
    let host = url.host_str()?.trim_start_matches("www.").to_owned();
    Some((url.to_string(), host))
}

fn parse_reading_add(args: &Value) -> Result<ReadingAddArgs, ToolRefusal> {
    if !only_keys(args, &["url", "title"]) {
        return Err(ToolRefusal::Invalid);
    }
    let raw = str_arg(args, "url", MAX_ADD_URL).ok_or(ToolRefusal::Argument("url"))?;
    let (url, host) = reading_address(&raw).ok_or(ToolRefusal::Argument("url"))?;
    let title = match args.get("title") {
        None | Some(Value::Null) => host.clone(),
        Some(_) => {
            let given = one_line(
                &str_arg(args, "title", MAX_ADD_TITLE).ok_or(ToolRefusal::Argument("title"))?,
                MAX_ADD_TITLE,
            );
            if given.is_empty() {
                host.clone()
            } else {
                given
            }
        }
    };
    Ok(ReadingAddArgs { url, host, title })
}

fn parse_reading_read(args: &Value) -> Result<ReadArgs, ToolRefusal> {
    if !only_keys(args, &["id", "read"]) {
        return Err(ToolRefusal::Invalid);
    }
    let id = id_arg(args, "id")?;
    let read = args
        .get("read")
        .and_then(Value::as_bool)
        .ok_or(ToolRefusal::Argument("read"))?;
    Ok(ReadArgs { id, read })
}

fn parse_reading_remove(args: &Value) -> Result<i64, ToolRefusal> {
    if !only_keys(args, &["id"]) {
        return Err(ToolRefusal::Invalid);
    }
    id_arg(args, "id")
}

/// The closed refusal of a reading list error. `Capacity` means too many calls
/// at once, which the model reads as unavailable for now.
fn reading_refused(error: ReadingListError) -> ToolRefusal {
    match error {
        ReadingListError::Invalid => ToolRefusal::Invalid,
        ReadingListError::NotFound => ToolRefusal::NotFound,
        ReadingListError::Capacity | ReadingListError::Unavailable => ToolRefusal::Unavailable,
    }
}

/// `<id> | <title> | <address> | read` or `unread`; the address has no query.
fn reading_line(item: &ReadingListItemView) -> Option<String> {
    let id = item.id.parse::<i64>().ok()?;
    let state = if item.read_at.is_some() {
        "read"
    } else {
        "unread"
    };
    Some(format!(
        "{} | {state}",
        bookmark_line(id, &item.title, &item.url)
    ))
}

/// The reading list as lines, newest first as the store gives them: unread only
/// when asked, at most [`MAX_LISTED`] lines, and a last line that counts the rest.
fn reading_text(items: &[ReadingListItemView], unread_only: bool) -> String {
    let matching: Vec<&ReadingListItemView> = items
        .iter()
        .filter(|item| !unread_only || item.read_at.is_none())
        .collect();
    if matching.is_empty() {
        let none = if items.is_empty() {
            "Nothing here yet."
        } else {
            "No unread items."
        };
        return none.to_owned();
    }
    let mut lines: Vec<String> = matching
        .iter()
        .copied()
        .take(MAX_LISTED)
        .filter_map(reading_line)
        .collect();
    if matching.len() > MAX_LISTED {
        lines.push(format!("{} more not shown.", matching.len() - MAX_LISTED));
    }
    join_bounded(&lines)
}

/// Validates a call without touching any store: its label and how many things
/// it changes. The preview adds the card rows that need the store.
fn check(tool: &str, args: &Value) -> Result<ToolPreview, ToolRefusal> {
    let mut preview = ToolPreview::default();
    match tool {
        BOOKMARKS_LIST => {
            parse_list(args)?;
            preview.label = "List bookmarks".to_owned();
        }
        FOLDER_CREATE => {
            parse_create(args)?;
            preview.label = "Create a bookmark folder".to_owned();
            preview.items = 1;
        }
        RENAME => {
            parse_rename(args)?;
            preview.label = "Rename a bookmark or folder".to_owned();
            preview.items = 1;
        }
        MOVE => {
            let moved = parse_move(args)?;
            preview.label = "Move bookmarks".to_owned();
            preview.items = u32::try_from(moved.ids.len()).unwrap_or(u32::MAX);
        }
        FOLDER_DELETE => {
            parse_folder_delete(args)?;
            preview.label = "Delete a bookmark folder".to_owned();
            preview.items = 1;
        }
        READING_LIST => {
            parse_reading_list(args)?;
            preview.label = "List the reading list".to_owned();
        }
        READING_LIST_ADD => {
            let add = parse_reading_add(args)?;
            preview.label = "Add to the reading list".to_owned();
            preview.items = 1;
            preview.rows = vec![
                ("Title".to_owned(), one_line(&add.title, TITLE_CHARS)),
                ("Site".to_owned(), add.host),
            ];
        }
        READING_LIST_READ => {
            parse_reading_read(args)?;
            preview.label = "Mark a reading list item as read or unread".to_owned();
            preview.items = 1;
        }
        READING_LIST_REMOVE => {
            parse_reading_remove(args)?;
            preview.label = "Remove from the reading list".to_owned();
            preview.items = 1;
        }
        _ => return Err(ToolRefusal::Invalid),
    }
    Ok(preview)
}

/// The closed refusal of a store refusal.
fn refused(failure: BookmarkFailure) -> ToolRefusal {
    match failure {
        BookmarkFailure::Missing => ToolRefusal::NotFound,
        BookmarkFailure::Full => ToolRefusal::TooLarge,
        BookmarkFailure::Cycle | BookmarkFailure::Invalid => ToolRefusal::Invalid,
        BookmarkFailure::Unavailable => ToolRefusal::Unavailable,
    }
}

/// `<id> | <title> | <address>` for a link, and `<id> | <title> | folder with
/// <n> inside` for a folder, `n` being its direct children.
fn node_line(node: &BookmarkNode) -> String {
    match node.url.as_deref() {
        Some(url) => bookmark_line(node.id, &node.title, url),
        None => format!(
            "{} | {} | folder with {} inside",
            node.id,
            one_line(&node.title, TITLE_CHARS),
            node.children
        ),
    }
}

/// The tools of this file: their names, texts and closed schemas.
pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let id = json!({"type": "integer", "minimum": 1, "maximum": i64::MAX});
    let place = json!({"type": "integer", "minimum": 0, "maximum": i64::MAX});
    let name = json!({"type": "string", "maxLength": MAX_NAME});
    vec![
        spec(
            BOOKMARKS_LIST,
            "List the folders and links of one bookmark folder (0 or none: the top level). One per line: id | title | address, or id | title | folder with n inside.",
            json!({"folder": place.clone()}),
            &[],
            Source::Bookmarks,
            Risk::ReadPrivate,
        ),
        spec(
            FOLDER_CREATE,
            "Create a bookmark folder with a name inside the folder with the given id (0 or none: the top level). Returns its id.",
            json!({"name": name.clone(), "parent": place.clone()}),
            &["name"],
            Source::Bookmarks,
            Risk::Change,
        ),
        spec(
            RENAME,
            "Rename a bookmark or bookmark folder by the id that bookmarks_list or bookmarks_search printed.",
            json!({"id": id.clone(), "name": name}),
            &["id", "name"],
            Source::Bookmarks,
            Risk::Change,
        ),
        spec(
            MOVE,
            "Move up to 50 bookmarks or folders, by their ids, to the end of a folder (0: the top level). A folder cannot go into itself.",
            json!({
                "ids": {"type": "array", "items": id.clone(), "maxItems": MAX_MOVE},
                "folder": place
            }),
            &["ids", "folder"],
            Source::Bookmarks,
            Risk::Change,
        ),
        spec(
            FOLDER_DELETE,
            "Delete a bookmark folder by its id, with everything inside it. A single bookmark is removed with bookmark_remove.",
            json!({"id": id.clone()}),
            &["id"],
            Source::Bookmarks,
            Risk::Destructive,
        ),
        spec(
            READING_LIST,
            "List the reading list, newest first, at most 50. One per line: id | title | address | read or unread.",
            json!({"unread_only": {"type": "boolean"}}),
            &[],
            Source::Bookmarks,
            Risk::ReadPrivate,
        ),
        spec(
            READING_LIST_ADD,
            "Add an http or https page to the reading list.",
            json!({"url": {"type": "string", "maxLength": MAX_ADD_URL}, "title": {"type": "string", "maxLength": MAX_ADD_TITLE}}),
            &["url"],
            Source::Bookmarks,
            Risk::Change,
        ),
        spec(
            READING_LIST_READ,
            "Mark a reading list item as read or unread, by the id that reading_list printed.",
            json!({"id": id.clone(), "read": {"type": "boolean"}}),
            &["id", "read"],
            Source::Bookmarks,
            Risk::Change,
        ),
        spec(
            READING_LIST_REMOVE,
            "Remove one item from the reading list, by the id that reading_list printed.",
            json!({"id": id}),
            &["id"],
            Source::Bookmarks,
            Risk::Change,
        ),
    ]
}

// -- store access ------------------------------------------------------------

impl SavedTools {
    /// One request to the store; a refusal of the store becomes its closed refusal.
    async fn ask(
        &self,
        profile: ProfileId,
        request: BookmarkRequest,
    ) -> Result<BookmarkReply, ToolRefusal> {
        match bookmark_request(Arc::clone(&self.store), profile, request).await? {
            BookmarkReply::Failed(failure) => Err(refused(failure)),
            reply => Ok(reply),
        }
    }

    /// The entries of `ids`, in the order asked; any missing one is `NotFound`.
    async fn entries(
        &self,
        profile: ProfileId,
        ids: Vec<i64>,
    ) -> Result<Vec<BookmarkEntry>, ToolRefusal> {
        let asked = ids.len();
        match self.ask(profile, BookmarkRequest::Entries { ids }).await? {
            BookmarkReply::Entries(entries) if entries.len() == asked => Ok(entries),
            BookmarkReply::Entries(_) => Err(ToolRefusal::NotFound),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    async fn entry(&self, profile: ProfileId, id: i64) -> Result<BookmarkEntry, ToolRefusal> {
        self.entries(profile, vec![id])
            .await?
            .into_iter()
            .next()
            .ok_or(ToolRefusal::NotFound)
    }

    /// The folder `id` names. A link is refused as `Argument(key)`, a missing
    /// bookmark as `NotFound`.
    async fn folder(
        &self,
        profile: ProfileId,
        id: i64,
        key: &'static str,
    ) -> Result<BookmarkEntry, ToolRefusal> {
        let entry = self.entry(profile, id).await?;
        if entry.url.is_some() {
            return Err(ToolRefusal::Argument(key));
        }
        Ok(entry)
    }

    /// The title of a place: `Top level` for none, else the folder's title.
    async fn place_title(
        &self,
        profile: ProfileId,
        place: Option<i64>,
        key: &'static str,
    ) -> Result<String, ToolRefusal> {
        match place {
            None => Ok("Top level".to_owned()),
            Some(id) => Ok(self.folder(profile, id, key).await?.title),
        }
    }

    /// Refuses, before anything moves, a folder that would go into itself or
    /// into one of the things being moved.
    async fn no_cycle(
        &self,
        profile: ProfileId,
        ids: &[i64],
        folder: Option<i64>,
    ) -> Result<(), ToolRefusal> {
        let Some(folder) = folder else {
            return Ok(());
        };
        match self
            .ask(profile, BookmarkRequest::Path { id: folder })
            .await?
        {
            BookmarkReply::Nodes(path) if path.iter().all(|node| !ids.contains(&node.id)) => Ok(()),
            BookmarkReply::Nodes(_) => Err(ToolRefusal::Argument("folder")),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    /// How many things lie inside a folder, at any depth.
    async fn inside(&self, profile: ProfileId, id: i64) -> Result<usize, ToolRefusal> {
        match self
            .ask(profile, BookmarkRequest::Subtree { root: Some(id) })
            .await?
        {
            BookmarkReply::Entries(entries) => Ok(entries.len().saturating_sub(1)),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    /// One reading list call through the shell; an error reply becomes its
    /// closed refusal.
    async fn reading_call(
        &self,
        profile: ProfileId,
        call: ReadingListCall,
    ) -> Result<ReadingListResponse, ToolRefusal> {
        match reading_list_request(&self.app, profile.to_string(), call).await {
            ReadingListResponse::Error { error } => Err(reading_refused(error)),
            reply => Ok(reply),
        }
    }

    /// Every item of the reading list, newest first.
    async fn reading_items(
        &self,
        profile: ProfileId,
    ) -> Result<Vec<ReadingListItemView>, ToolRefusal> {
        match self.reading_call(profile, ReadingListCall::List).await? {
            ReadingListResponse::List { items } => Ok(items),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    /// The item with `id`; a missing one is `NotFound`.
    async fn reading_item(
        &self,
        profile: ProfileId,
        id: i64,
    ) -> Result<ReadingListItemView, ToolRefusal> {
        let wanted = id.to_string();
        self.reading_items(profile)
            .await?
            .into_iter()
            .find(|item| item.id == wanted)
            .ok_or(ToolRefusal::NotFound)
    }
}

impl AppTools for SavedTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            let mut preview = check(&request.name, &request.args)?;
            let profile = request.profile;
            match request.name.as_str() {
                FOLDER_CREATE => {
                    let args = parse_create(&request.args)?;
                    let place = self.place_title(profile, args.parent, "parent").await?;
                    preview.rows = vec![
                        ("Name".to_owned(), one_line(&args.name, TITLE_CHARS)),
                        ("Place".to_owned(), one_line(&place, TITLE_CHARS)),
                    ];
                }
                RENAME => {
                    let args = parse_rename(&request.args)?;
                    let entry = self.entry(profile, args.id).await?;
                    preview.rows = vec![
                        ("Was".to_owned(), one_line(&entry.title, TITLE_CHARS)),
                        ("Now".to_owned(), one_line(&args.name, TITLE_CHARS)),
                    ];
                }
                MOVE => {
                    let args = parse_move(&request.args)?;
                    self.entries(profile, args.ids.clone()).await?;
                    let place = self.place_title(profile, args.folder, "folder").await?;
                    self.no_cycle(profile, &args.ids, args.folder).await?;
                    preview.rows = vec![
                        ("Count".to_owned(), args.ids.len().to_string()),
                        ("To".to_owned(), one_line(&place, TITLE_CHARS)),
                    ];
                }
                FOLDER_DELETE => {
                    let id = parse_folder_delete(&request.args)?;
                    let folder = self.folder(profile, id, "id").await?;
                    let inside = self.inside(profile, id).await?;
                    // The folder and everything in it.
                    preview.items = u32::try_from(inside + 1).unwrap_or(u32::MAX);
                    preview.rows = vec![
                        ("Folder".to_owned(), one_line(&folder.title, TITLE_CHARS)),
                        ("Entries".to_owned(), inside.to_string()),
                    ];
                }
                READING_LIST_READ => {
                    let args = parse_reading_read(&request.args)?;
                    let item = self.reading_item(profile, args.id).await?;
                    let status = if args.read { "Read" } else { "Unread" };
                    preview.rows = vec![
                        ("Title".to_owned(), one_line(&item.title, TITLE_CHARS)),
                        ("Status".to_owned(), status.to_owned()),
                    ];
                }
                READING_LIST_REMOVE => {
                    let id = parse_reading_remove(&request.args)?;
                    let item = self.reading_item(profile, id).await?;
                    preview.rows = vec![("Title".to_owned(), one_line(&item.title, TITLE_CHARS))];
                }
                _ => {}
            }
            Ok(preview)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            check(&request.name, &request.args)?;
            let profile = request.profile;
            let mut undo = None;
            let content = match request.name.as_str() {
                BOOKMARKS_LIST => {
                    let folder = parse_list(&request.args)?;
                    if let Some(id) = folder {
                        self.folder(profile, id, "folder").await?;
                    }
                    let reply = self
                        .ask(profile, BookmarkRequest::Children { parent: folder })
                        .await?;
                    let BookmarkReply::Nodes(nodes) = reply else {
                        return Err(ToolRefusal::Unavailable);
                    };
                    let lines: Vec<String> = nodes.iter().map(node_line).collect();
                    if lines.is_empty() {
                        "Nothing here yet.".to_owned()
                    } else {
                        join_bounded(&lines)
                    }
                }
                FOLDER_CREATE => {
                    let args = parse_create(&request.args)?;
                    if let Some(id) = args.parent {
                        self.folder(profile, id, "parent").await?;
                    }
                    let reply = self
                        .ask(
                            profile,
                            BookmarkRequest::AddFolder {
                                parent: args.parent,
                                title: args.name,
                            },
                        )
                        .await?;
                    let BookmarkReply::Added(id) = reply else {
                        return Err(ToolRefusal::Unavailable);
                    };
                    format!("Bookmark folder created as id {id}.")
                }
                RENAME => {
                    let args = parse_rename(&request.args)?;
                    let before = self.entry(profile, args.id).await?;
                    let reply = self
                        .ask(
                            profile,
                            BookmarkRequest::Rename {
                                id: args.id,
                                title: args.name,
                            },
                        )
                        .await?;
                    if !matches!(reply, BookmarkReply::Done) {
                        return Err(ToolRefusal::Unavailable);
                    }
                    undo = Some(UndoAction::BookmarkRename {
                        id: args.id,
                        title: before.title,
                    });
                    "Renamed.".to_owned()
                }
                MOVE => {
                    let args = parse_move(&request.args)?;
                    self.entries(profile, args.ids.clone()).await?;
                    self.place_title(profile, args.folder, "folder").await?;
                    self.no_cycle(profile, &args.ids, args.folder).await?;
                    let mut moved = 0_usize;
                    let mut stopped = None;
                    let mut places = Vec::new();
                    for id in &args.ids {
                        // Read right before its move: earlier moves shift places.
                        let before = match self.entry(profile, *id).await {
                            Ok(entry) => (entry.id, entry.parent, entry.index),
                            Err(refusal) => {
                                stopped = Some(refusal);
                                break;
                            }
                        };
                        let call = BookmarkRequest::Move {
                            id: *id,
                            parent: args.folder,
                            // Past the last sibling, so the move goes to the end.
                            index: u32::MAX,
                        };
                        match self.ask(profile, call).await {
                            Ok(BookmarkReply::Done) => {
                                moved += 1;
                                places.push(before);
                            }
                            Ok(_) => {
                                stopped = Some(ToolRefusal::Unavailable);
                                break;
                            }
                            Err(refusal) => {
                                stopped = Some(refusal);
                                break;
                            }
                        }
                    }
                    undo =
                        (!places.is_empty()).then_some(UndoAction::BookmarkMove { moved: places });
                    match stopped {
                        None => format!("Moved {moved} bookmarks or folders."),
                        Some(refusal) if moved == 0 => return Err(refusal),
                        Some(_) => format!(
                            "Moved {moved} of {} bookmarks or folders; the rest could not be moved.",
                            args.ids.len()
                        ),
                    }
                }
                FOLDER_DELETE => {
                    let id = parse_folder_delete(&request.args)?;
                    self.folder(profile, id, "id").await?;
                    let reply = self.ask(profile, BookmarkRequest::Remove { id }).await?;
                    if !matches!(reply, BookmarkReply::Done) {
                        return Err(ToolRefusal::Unavailable);
                    }
                    "Bookmark folder deleted, with everything in it.".to_owned()
                }
                READING_LIST => {
                    let unread_only = parse_reading_list(&request.args)?;
                    let items = self.reading_items(profile).await?;
                    reading_text(&items, unread_only)
                }
                READING_LIST_ADD => {
                    let add = parse_reading_add(&request.args)?;
                    let call = ReadingListCall::Add {
                        url: add.url,
                        title: add.title,
                    };
                    match self.reading_call(profile, call).await? {
                        ReadingListResponse::Added { item } => {
                            format!("Added to the reading list as id {}.", item.id)
                        }
                        _ => return Err(ToolRefusal::Unavailable),
                    }
                }
                READING_LIST_READ => {
                    let args = parse_reading_read(&request.args)?;
                    let call = ReadingListCall::MarkRead {
                        id: args.id.to_string(),
                        read: args.read,
                    };
                    if !matches!(
                        self.reading_call(profile, call).await?,
                        ReadingListResponse::Marked
                    ) {
                        return Err(ToolRefusal::Unavailable);
                    }
                    if args.read {
                        "Marked as read.".to_owned()
                    } else {
                        "Marked as unread.".to_owned()
                    }
                }
                READING_LIST_REMOVE => {
                    let id = parse_reading_remove(&request.args)?;
                    let call = ReadingListCall::Remove { id: id.to_string() };
                    if !matches!(
                        self.reading_call(profile, call).await?,
                        ReadingListResponse::Removed
                    ) {
                        return Err(ToolRefusal::Unavailable);
                    }
                    "Removed from the reading list.".to_owned()
                }
                _ => return Err(ToolRefusal::Invalid),
            };
            match request.name.as_str() {
                FOLDER_CREATE | RENAME | MOVE | FOLDER_DELETE => {
                    crate::announce_saved(&self.app, "bookmarks");
                }
                READING_LIST_ADD | READING_LIST_READ | READING_LIST_REMOVE => {
                    crate::announce_saved(&self.app, "reading_list");
                }
                _ => {}
            }
            Ok(ToolOutput { content, undo })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_of_zero_is_the_top_level() {
        assert_eq!(parse_list(&json!({})), Ok(None));
        assert_eq!(parse_list(&Value::Null), Ok(None));
        assert_eq!(parse_list(&json!({"folder": 0})), Ok(None));
        assert_eq!(parse_list(&json!({"folder": 7})), Ok(Some(7)));
        assert_eq!(
            parse_list(&json!({"folder": -1})),
            Err(ToolRefusal::Argument("folder"))
        );
        assert_eq!(
            parse_list(&json!({"folder": "7"})),
            Err(ToolRefusal::Argument("folder"))
        );
        assert_eq!(parse_list(&json!({"x": 1})), Err(ToolRefusal::Invalid));
        assert_eq!(
            parse_create(&json!({"name": "Read", "parent": null})),
            Ok(CreateArgs {
                name: "Read".into(),
                parent: None
            })
        );
    }

    #[test]
    fn a_name_is_one_to_two_hundred_characters() {
        assert_eq!(parse_create(&json!({})), Err(ToolRefusal::Argument("name")));
        let too_long = "x".repeat(201);
        for bad in ["", "   ", too_long.as_str()] {
            assert_eq!(
                parse_create(&json!({"name": bad})),
                Err(ToolRefusal::Argument("name")),
                "{bad}"
            );
        }
        assert!(parse_create(&json!({"name": "x".repeat(200)})).is_ok());
        assert_eq!(
            parse_create(&json!({"name": "a", "extra": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_rename_needs_a_positive_id_and_a_name() {
        assert_eq!(
            parse_rename(&json!({"name": "x"})),
            Err(ToolRefusal::Argument("id"))
        );
        assert_eq!(
            parse_rename(&json!({"id": 3})),
            Err(ToolRefusal::Argument("name"))
        );
        assert_eq!(
            parse_rename(&json!({"id": 0, "name": "x"})),
            Err(ToolRefusal::Argument("id"))
        );
        assert_eq!(
            parse_rename(&json!({"id": 3, "name": "x"})),
            Ok(RenameArgs {
                id: 3,
                name: "x".into()
            })
        );
        assert_eq!(
            parse_rename(&json!({"id": 3, "name": "x", "folder": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_move_takes_one_to_fifty_distinct_ids_and_a_folder() {
        let ids = |count: usize| (1..=count).map(|id| json!(id)).collect::<Vec<Value>>();
        assert_eq!(
            parse_move(&json!({"ids": [], "folder": 2})),
            Err(ToolRefusal::Argument("ids"))
        );
        assert_eq!(
            parse_move(&json!({"ids": ids(51), "folder": 2})),
            Err(ToolRefusal::Argument("ids"))
        );
        assert!(parse_move(&json!({"ids": ids(50), "folder": 2})).is_ok());
        assert_eq!(
            parse_move(&json!({"ids": [1, 1], "folder": 2})),
            Err(ToolRefusal::Argument("ids"))
        );
        assert_eq!(
            parse_move(&json!({"ids": [0], "folder": 2})),
            Err(ToolRefusal::Argument("ids"))
        );
        assert_eq!(
            parse_move(&json!({"ids": [1]})),
            Err(ToolRefusal::Argument("folder"))
        );
        assert_eq!(
            parse_move(&json!({"ids": [1], "folder": 0})),
            Ok(MoveArgs {
                ids: vec![1],
                folder: None
            })
        );
        assert_eq!(
            parse_move(&json!({"ids": [1], "folder": 2, "x": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_folder_delete_takes_one_positive_id_only() {
        assert_eq!(parse_folder_delete(&json!({"id": 5})), Ok(5));
        for (bad, refusal) in [
            (json!({}), ToolRefusal::Argument("id")),
            (json!({"id": 0}), ToolRefusal::Argument("id")),
            (json!({"id": "5"}), ToolRefusal::Argument("id")),
            (json!({"id": 5, "x": 1}), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_folder_delete(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn check_labels_each_tool_and_refuses_the_unknown() {
        assert_eq!(
            check(BOOKMARKS_LIST, &json!({})).unwrap().label,
            "List bookmarks"
        );
        assert_eq!(
            check(FOLDER_CREATE, &json!({"name": "Read"}))
                .unwrap()
                .label,
            "Create a bookmark folder"
        );
        assert_eq!(
            check(FOLDER_DELETE, &json!({"id": 9})).unwrap().label,
            "Delete a bookmark folder"
        );
        assert_eq!(
            check("bookmark_folder_open", &json!({})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_change_counts_what_it_changes_and_a_look_counts_none() {
        assert_eq!(check(BOOKMARKS_LIST, &json!({})).unwrap().items, 0);
        assert_eq!(
            check(FOLDER_CREATE, &json!({"name": "Read"}))
                .unwrap()
                .items,
            1
        );
        assert_eq!(
            check(MOVE, &json!({"ids": [4, 5, 6], "folder": 2}))
                .unwrap()
                .items,
            3
        );
    }

    #[test]
    fn a_store_refusal_becomes_its_closed_refusal() {
        assert_eq!(refused(BookmarkFailure::Missing), ToolRefusal::NotFound);
        assert_eq!(refused(BookmarkFailure::Full), ToolRefusal::TooLarge);
        assert_eq!(refused(BookmarkFailure::Cycle), ToolRefusal::Invalid);
        assert_eq!(
            refused(BookmarkFailure::Unavailable),
            ToolRefusal::Unavailable
        );
    }

    #[test]
    fn a_folder_line_counts_what_is_inside_and_a_link_line_keeps_no_query() {
        let folder = BookmarkNode {
            id: 3,
            parent: None,
            url: None,
            title: "Read\nlater".into(),
            children: 4,
        };
        assert_eq!(node_line(&folder), "3 | Read later | folder with 4 inside");
        let link = BookmarkNode {
            id: 4,
            parent: Some(3),
            url: Some("https://example.com/p?token=Z".into()),
            title: "Post".into(),
            children: 0,
        };
        let line = node_line(&link);
        assert_eq!(line, "4 | Post | https://example.com/p");
        assert!(!line.contains("token"));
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
                (
                    BOOKMARKS_LIST.to_owned(),
                    Source::Bookmarks,
                    Risk::ReadPrivate
                ),
                (FOLDER_CREATE.to_owned(), Source::Bookmarks, Risk::Change),
                (RENAME.to_owned(), Source::Bookmarks, Risk::Change),
                (MOVE.to_owned(), Source::Bookmarks, Risk::Change),
                (
                    FOLDER_DELETE.to_owned(),
                    Source::Bookmarks,
                    Risk::Destructive
                ),
                (
                    READING_LIST.to_owned(),
                    Source::Bookmarks,
                    Risk::ReadPrivate
                ),
                (READING_LIST_ADD.to_owned(), Source::Bookmarks, Risk::Change),
                (
                    READING_LIST_READ.to_owned(),
                    Source::Bookmarks,
                    Risk::Change
                ),
                (
                    READING_LIST_REMOVE.to_owned(),
                    Source::Bookmarks,
                    Risk::Change
                ),
            ]
        );
    }

    #[test]
    fn every_tool_has_one_row_in_its_group() {
        let rows: Vec<(&str, &str, &str)> = ROWS
            .iter()
            .map(|row| (row.group, row.action, row.inner))
            .collect();
        assert_eq!(
            rows,
            [
                ("saved_find", "bookmarks_list", BOOKMARKS_LIST),
                ("saved_change", "bookmark_folder", FOLDER_CREATE),
                ("saved_change", "rename_bookmark", RENAME),
                ("saved_change", "move_bookmarks", MOVE),
                ("browser_delete", "bookmark_folder", FOLDER_DELETE),
                ("saved_find", "reading_list", READING_LIST),
                ("saved_change", "read_later", READING_LIST_ADD),
                ("saved_change", "mark_read_later", READING_LIST_READ),
                ("saved_change", "remove_read_later", READING_LIST_REMOVE),
            ]
        );
        assert!(ROWS.iter().all(|row| row.outside));
    }

    #[test]
    fn the_reading_list_takes_an_optional_unread_flag_only() {
        assert_eq!(parse_reading_list(&json!({})), Ok(false));
        assert_eq!(parse_reading_list(&Value::Null), Ok(false));
        assert_eq!(parse_reading_list(&json!({"unread_only": null})), Ok(false));
        assert_eq!(parse_reading_list(&json!({"unread_only": true})), Ok(true));
        assert_eq!(
            parse_reading_list(&json!({"unread_only": "yes"})),
            Err(ToolRefusal::Argument("unread_only"))
        );
        assert_eq!(
            parse_reading_list(&json!({"x": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_reading_add_takes_an_http_or_https_page_only() {
        assert_eq!(
            parse_reading_add(&json!({"url": "https://example.com/post", "title": "A post"})),
            Ok(ReadingAddArgs {
                url: "https://example.com/post".into(),
                host: "example.com".into(),
                title: "A post".into(),
            })
        );
        assert_eq!(
            parse_reading_add(&json!({"url": "https://www.example.com/a"})),
            Ok(ReadingAddArgs {
                url: "https://www.example.com/a".into(),
                host: "example.com".into(),
                title: "example.com".into(),
            })
        );
        for bad in [
            "javascript:alert(1)",
            "ftp://example.com/file",
            "file:///C:/Users/secret.txt",
            "",
            "   ",
        ] {
            assert_eq!(
                parse_reading_add(&json!({"url": bad})),
                Err(ToolRefusal::Argument("url")),
                "{bad}"
            );
        }
        assert_eq!(
            parse_reading_add(&json!({})),
            Err(ToolRefusal::Argument("url"))
        );
        assert_eq!(
            parse_reading_add(&json!({"url": 5})),
            Err(ToolRefusal::Argument("url"))
        );
        let too_long = format!("https://example.com/{}", "a".repeat(MAX_ADD_URL));
        assert_eq!(
            parse_reading_add(&json!({"url": too_long})),
            Err(ToolRefusal::Argument("url"))
        );
    }

    #[test]
    fn a_reading_add_title_has_one_to_128_characters() {
        let long = "x".repeat(MAX_ADD_TITLE + 1);
        assert_eq!(
            parse_reading_add(&json!({"url": "https://example.com/a", "title": long})),
            Err(ToolRefusal::Argument("title"))
        );
        assert_eq!(
            parse_reading_add(&json!({"url": "https://example.com/a", "title": ""})),
            Err(ToolRefusal::Argument("title"))
        );
        assert!(parse_reading_add(&json!({
            "url": "https://example.com/a",
            "title": "x".repeat(MAX_ADD_TITLE)
        }))
        .is_ok());
        assert_eq!(
            parse_reading_add(&json!({"url": "https://example.com/a", "title": 7})),
            Err(ToolRefusal::Argument("title"))
        );
        assert_eq!(
            parse_reading_add(&json!({"url": "https://example.com/a", "folder": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_reading_read_needs_a_positive_id_and_a_flag() {
        assert_eq!(
            parse_reading_read(&json!({"id": 3, "read": true})),
            Ok(ReadArgs { id: 3, read: true })
        );
        assert_eq!(
            parse_reading_read(&json!({"read": true})),
            Err(ToolRefusal::Argument("id"))
        );
        assert_eq!(
            parse_reading_read(&json!({"id": 0, "read": true})),
            Err(ToolRefusal::Argument("id"))
        );
        assert_eq!(
            parse_reading_read(&json!({"id": "3", "read": true})),
            Err(ToolRefusal::Argument("id"))
        );
        assert_eq!(
            parse_reading_read(&json!({"id": 3})),
            Err(ToolRefusal::Argument("read"))
        );
        assert_eq!(
            parse_reading_read(&json!({"id": 3, "read": "yes"})),
            Err(ToolRefusal::Argument("read"))
        );
        assert_eq!(
            parse_reading_read(&json!({"id": 3, "read": true, "x": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_reading_remove_takes_one_positive_id_only() {
        assert_eq!(parse_reading_remove(&json!({"id": 5})), Ok(5));
        for (bad, refusal) in [
            (json!({}), ToolRefusal::Argument("id")),
            (json!({"id": -1}), ToolRefusal::Argument("id")),
            (json!({"id": 5, "x": 1}), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_reading_remove(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn the_reading_tools_label_themselves_and_count_their_changes() {
        assert_eq!(
            check(READING_LIST, &json!({})).unwrap(),
            ToolPreview {
                label: "List the reading list".into(),
                ..ToolPreview::default()
            }
        );
        let add = check(READING_LIST_ADD, &json!({"url": "https://example.com/a"})).unwrap();
        assert_eq!(add.label, "Add to the reading list");
        assert_eq!(add.items, 1);
        assert_eq!(
            add.rows,
            [
                ("Title".to_owned(), "example.com".to_owned()),
                ("Site".to_owned(), "example.com".to_owned()),
            ]
        );
        assert_eq!(
            check(READING_LIST_READ, &json!({"id": 2, "read": false}))
                .unwrap()
                .items,
            1
        );
        assert_eq!(
            check(READING_LIST_REMOVE, &json!({"id": 2})).unwrap().items,
            1
        );
        assert_eq!(
            check(READING_LIST_ADD, &json!({})),
            Err(ToolRefusal::Argument("url"))
        );
    }

    #[test]
    fn a_reading_store_refusal_becomes_its_closed_refusal() {
        assert_eq!(
            reading_refused(ReadingListError::Invalid),
            ToolRefusal::Invalid
        );
        assert_eq!(
            reading_refused(ReadingListError::NotFound),
            ToolRefusal::NotFound
        );
        assert_eq!(
            reading_refused(ReadingListError::Capacity),
            ToolRefusal::Unavailable
        );
        assert_eq!(
            reading_refused(ReadingListError::Unavailable),
            ToolRefusal::Unavailable
        );
    }

    fn item(id: i64, read: bool) -> ReadingListItemView {
        ReadingListItemView {
            id: id.to_string(),
            url: format!("https://example.com/{id}?token=Z"),
            title: format!("Post {id}"),
            added_at: id.to_string(),
            read_at: read.then(|| "1".to_owned()),
            icon: None,
        }
    }

    #[test]
    fn a_reading_line_keeps_no_query_and_says_read_or_unread() {
        let line = reading_line(&item(4, true)).unwrap();
        assert_eq!(line, "4 | Post 4 | https://example.com/4 | read");
        assert!(!line.contains("token"));
        assert_eq!(
            reading_line(&item(5, false)).unwrap(),
            "5 | Post 5 | https://example.com/5 | unread"
        );
    }

    #[test]
    fn the_reading_list_lists_at_most_fifty_and_counts_the_rest() {
        let items: Vec<ReadingListItemView> = (1..=52).map(|id| item(id, id % 2 == 0)).collect();
        assert_eq!(reading_text(&[], false), "Nothing here yet.");
        let text = reading_text(&items, false);
        assert_eq!(text.lines().count(), 51);
        assert!(text.ends_with("2 more not shown."));
        // Only the odd ids are unread: 26 lines, all of them shown.
        let unread = reading_text(&items, true);
        assert_eq!(unread.lines().count(), 26);
        assert!(unread.lines().all(|line| line.ends_with("| unread")));
        assert_eq!(reading_text(&[], true), "Nothing here yet.");
        assert_eq!(reading_text(&[item(2, true)], true), "No unread items.");
    }
}
