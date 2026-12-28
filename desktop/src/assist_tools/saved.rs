//! Bookmark folders for Ask Zephium (`docs/fork-ai-tools.md`): `bookmarks_list`,
//! `bookmark_folder_create`, `bookmark_rename`, `bookmark_move` and
//! `bookmark_folder_delete`. The search, add and remove of a link stay in
//! `data.rs`. A folder delete always asks, because nothing puts the folder back,
//! and a move is checked up front, so a refusal never leaves a half-moved tree
//! unexplained.

use std::sync::Arc;

use serde_json::{json, Value};
use zephium_core::bookmarks::{
    BookmarkEntry, BookmarkFailure, BookmarkNode, BookmarkReply, BookmarkRequest,
};
use zephium_core::ids::ProfileId;
use zephium_core::ports::store::Store as _;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{join_bounded, no_arguments, one_line, private_now, spec};
use super::data::bookmark_line;

const BOOKMARKS_LIST: &str = "bookmarks_list";
const FOLDER_CREATE: &str = "bookmark_folder_create";
const RENAME: &str = "bookmark_rename";
const MOVE: &str = "bookmark_move";
const FOLDER_DELETE: &str = "bookmark_folder_delete";
/// Longest name of a bookmark or folder, in characters.
const MAX_NAME: usize = 200;
/// Most bookmarks or folders one move call moves.
const MAX_MOVE: usize = 50;
/// Longest title in a line or a card row, in characters.
const TITLE_CHARS: usize = 100;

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
    store: Arc<zephium_store::SqliteStore>,
}

impl SavedTools {
    /// Bookmarks need no app handle; the constructor keeps the shape of the other
    /// adapters, which `assist_tools::build` calls the same way.
    pub(crate) fn new(_app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { store }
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
            json!({"id": id}),
            &["id"],
            Source::Bookmarks,
            Risk::Destructive,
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
                    "Renamed.".to_owned()
                }
                MOVE => {
                    let args = parse_move(&request.args)?;
                    self.entries(profile, args.ids.clone()).await?;
                    self.place_title(profile, args.folder, "folder").await?;
                    self.no_cycle(profile, &args.ids, args.folder).await?;
                    let mut moved = 0_usize;
                    let mut stopped = None;
                    for id in &args.ids {
                        let call = BookmarkRequest::Move {
                            id: *id,
                            parent: args.folder,
                            // Past the last sibling, so the move goes to the end.
                            index: u32::MAX,
                        };
                        match self.ask(profile, call).await {
                            Ok(BookmarkReply::Done) => moved += 1,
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
                _ => return Err(ToolRefusal::Invalid),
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
            ]
        );
        assert!(ROWS.iter().all(|row| row.outside));
    }
}
