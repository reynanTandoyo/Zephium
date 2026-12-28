//! Bookmarks, History and Downloads for Ask Zephium (T-583):
//! `bookmarks_search`, `bookmark_add`, `bookmark_remove`, `history_search` and
//! `downloads_list`. Addresses the assistant sees never carry a query string,
//! a fragment or credentials (they can hold tokens), a download is shown by its
//! id, file name and the host it came from and never by a local path, and a bookmark
//! can only be removed when it is a link, never a whole folder.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::Manager as _;
use zephium_core::bookmarks::{BookmarkEntry, BookmarkReply, BookmarkRequest};
use zephium_core::downloads::{DownloadCall, DownloadCompletion, DownloadResponse};
use zephium_core::ids::ProfileId;
use zephium_core::ports::store::Store as _;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::{RemovedBookmark, UndoAction};

use super::common::{join_bounded, no_arguments, one_line, private_now, spec};

const BOOKMARKS_SEARCH: &str = "bookmarks_search";
const BOOKMARK_ADD: &str = "bookmark_add";
const BOOKMARK_REMOVE: &str = "bookmark_remove";
const HISTORY_SEARCH: &str = "history_search";
const DOWNLOADS_LIST: &str = "downloads_list";
const MAX_QUERY: usize = 200;
const MAX_URL: usize = 2_048;
const MAX_TITLE: usize = 200;
/// Longest title in a line, in characters.
const TITLE_CHARS: usize = 100;
/// Longest wait for the shell to answer a download list.
const DOWNLOAD_WAIT: Duration = Duration::from_secs(8);

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "saved_find",
        action: "bookmarks",
        inner: "bookmarks_search",
        outside: true,
    },
    Row {
        group: "saved_change",
        action: "add_bookmark",
        inner: "bookmark_add",
        outside: true,
    },
    Row {
        group: "saved_change",
        action: "remove_bookmark",
        inner: "bookmark_remove",
        outside: true,
    },
    Row {
        group: "saved_find",
        action: "history",
        inner: "history_search",
        outside: true,
    },
    Row {
        group: "saved_find",
        action: "downloads",
        inner: "downloads_list",
        outside: true,
    },
];

pub(crate) struct DataTools {
    app: tauri::AppHandle,
    store: Arc<zephium_store::SqliteStore>,
}

impl DataTools {
    pub(crate) fn new(app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { app, store }
    }
}

// -- pure parts --------------------------------------------------------------

/// A web address without credentials, query string or fragment. `None` for
/// anything that is not an ordinary web page.
fn clean_address(raw: &str) -> Option<String> {
    zephium_core::navigation::external_target(&strip_secrets(raw)).map(|url| url.to_string())
}

/// `raw` without anything after the first `?` or `#` and without a
/// `user:password@` part, so the navigation check never sees a credential.
fn strip_secrets(raw: &str) -> String {
    let raw = raw.trim();
    let end = raw.find(['?', '#']).unwrap_or(raw.len());
    let base = &raw[..end];
    match base.split_once("://") {
        Some((scheme, rest)) => {
            let split = rest.find('/').unwrap_or(rest.len());
            let (authority, path) = rest.split_at(split);
            let host = authority.rsplit('@').next().unwrap_or(authority);
            format!("{scheme}://{host}{path}")
        }
        None => base.to_owned(),
    }
}

/// The host of a web address, without a leading `www.`.
fn host_of(raw: &str) -> String {
    zephium_app::work_sites::host_of(raw)
        .map(|host| host.trim_start_matches("www.").to_owned())
        .unwrap_or_default()
}

/// A bookmark address to add: an http or https page only (`javascript:`,
/// `file:` and everything else are refused), as typed, up to 2,048 characters.
fn bookmark_address(raw: &str) -> Option<String> {
    zephium_core::navigation::web_address(raw).map(|url| url.to_string())
}

fn limit_arg(args: &Value, max: u64, default: u64) -> Result<usize, ToolRefusal> {
    let value = match args.get("limit") {
        None | Some(Value::Null) => default,
        Some(_) => uint_arg(args, "limit", 1, max).ok_or(ToolRefusal::Argument("limit"))?,
    };
    usize::try_from(value).map_err(|_| ToolRefusal::Argument("limit"))
}

fn query_arg(args: &Value) -> Result<String, ToolRefusal> {
    str_arg(args, "query", MAX_QUERY).ok_or(ToolRefusal::Argument("query"))
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SearchArgs {
    query: String,
    limit: usize,
}

fn parse_bookmarks_search(args: &Value) -> Result<SearchArgs, ToolRefusal> {
    if !only_keys(args, &["query", "limit"]) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(SearchArgs {
        query: query_arg(args)?,
        limit: limit_arg(args, 20, 10)?,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct HistoryArgs {
    query: String,
    days: u64,
    limit: usize,
}

fn parse_history(args: &Value) -> Result<HistoryArgs, ToolRefusal> {
    if !only_keys(args, &["query", "days", "limit"]) {
        return Err(ToolRefusal::Invalid);
    }
    let days = match args.get("days") {
        None | Some(Value::Null) => 30,
        Some(_) => uint_arg(args, "days", 1, 90).ok_or(ToolRefusal::Argument("days"))?,
    };
    Ok(HistoryArgs {
        query: query_arg(args)?,
        days,
        limit: limit_arg(args, 20, 10)?,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct AddArgs {
    url: String,
    title: Option<String>,
}

fn parse_add(args: &Value) -> Result<AddArgs, ToolRefusal> {
    if !only_keys(args, &["url", "title"]) {
        return Err(ToolRefusal::Invalid);
    }
    let raw = str_arg(args, "url", MAX_URL).ok_or(ToolRefusal::Argument("url"))?;
    let url = bookmark_address(&raw).ok_or(ToolRefusal::Argument("url"))?;
    let title = match args.get("title") {
        None | Some(Value::Null) => None,
        Some(_) => Some(one_line(
            &str_arg(args, "title", MAX_TITLE).ok_or(ToolRefusal::Argument("title"))?,
            MAX_TITLE,
        )),
    };
    Ok(AddArgs { url, title })
}

fn parse_remove(args: &Value) -> Result<i64, ToolRefusal> {
    if !only_keys(args, &["id"]) {
        return Err(ToolRefusal::Invalid);
    }
    let id = uint_arg(args, "id", 1, i64::MAX as u64).ok_or(ToolRefusal::Argument("id"))?;
    i64::try_from(id).map_err(|_| ToolRefusal::Argument("id"))
}

pub(super) fn bookmark_line(id: i64, title: &str, url: &str) -> String {
    format!(
        "{id} | {} | {}",
        one_line(title, TITLE_CHARS),
        clean_address(url).unwrap_or_else(|| "(not a web address)".to_owned())
    )
}

fn history_line(title: &str, url: &str) -> String {
    format!(
        "{} | {}",
        one_line(title, TITLE_CHARS),
        clean_address(url).unwrap_or_else(|| "(not a web address)".to_owned())
    )
}

/// What `downloads_list` shows of one download.
#[derive(Clone, Debug, Eq, PartialEq)]
struct DownloadRow {
    id: String,
    filename: String,
    source: String,
    state: String,
    received: u64,
    total: Option<u64>,
    created_at: i64,
}

/// A file name and nothing else: anything before the last `\` or `/` is
/// dropped, so a path in the input never reaches the output.
fn file_name_only(name: &str) -> String {
    let last = name.rsplit(['\\', '/']).next().unwrap_or_default();
    one_line(last, TITLE_CHARS)
}

fn size_text(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    const GIB: u64 = MIB * 1024;
    match bytes {
        b if b >= GIB => format!("{:.1} GB", b as f64 / GIB as f64),
        b if b >= MIB => format!("{:.1} MB", b as f64 / MIB as f64),
        b if b >= KIB => format!("{:.1} KB", b as f64 / KIB as f64),
        b => format!("{b} B"),
    }
}

fn when_text(seconds: i64) -> String {
    zephium_calendar::jiff::Timestamp::from_second(seconds)
        .map(|at| at.strftime("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|_| "unknown".to_owned())
}

/// `<id> | <file name> | <host> | <state> | <size> | <when>`.
fn download_line(row: &DownloadRow) -> String {
    let size = size_text(row.total.unwrap_or(row.received));
    format!(
        "{} | {} | {} | {} | {} | {}",
        one_line(&row.id, 40),
        file_name_only(&row.filename),
        one_line(&host_of(&row.source), 100),
        one_line(&row.state, 20),
        size,
        when_text(row.created_at),
    )
}

fn lines_or(lines: &[String], none: &str) -> String {
    if lines.is_empty() {
        none.to_owned()
    } else {
        join_bounded(lines)
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let query = json!({"type": "string", "maxLength": MAX_QUERY});
    vec![
        spec(
            BOOKMARKS_SEARCH,
            "Search the person's bookmarks. One per line as: id | title | address.",
            json!({"query": query.clone(), "limit": {"type": "integer", "minimum": 1, "maximum": 20}}),
            &["query"],
            Source::Bookmarks,
            Risk::ReadPrivate,
        ),
        spec(
            BOOKMARK_ADD,
            "Add a bookmark for an http or https page.",
            json!({"url": {"type": "string", "maxLength": MAX_URL}, "title": {"type": "string", "maxLength": MAX_TITLE}}),
            &["url"],
            Source::Bookmarks,
            Risk::Change,
        ),
        spec(
            BOOKMARK_REMOVE,
            "Remove one bookmark by the id bookmarks_search printed. A folder cannot be removed.",
            json!({"id": {"type": "integer", "minimum": 1, "maximum": i64::MAX}}),
            &["id"],
            Source::Bookmarks,
            Risk::Change,
        ),
        spec(
            HISTORY_SEARCH,
            "Search the person's browsing history. One per line as: title | address without query string.",
            json!({
                "query": query,
                "days": {"type": "integer", "minimum": 1, "maximum": 90},
                "limit": {"type": "integer", "minimum": 1, "maximum": 20}
            }),
            &["query"],
            Source::History,
            Risk::ReadPrivate,
        ),
        spec(
            DOWNLOADS_LIST,
            "List recent downloads. One per line as: id | file name | site | state | size | when. Local paths are not available.",
            json!({"limit": {"type": "integer", "minimum": 1, "maximum": 20}}),
            &[],
            Source::Downloads,
            Risk::ReadPrivate,
        ),
    ]
}

/// Validates a call without touching any store.
pub(super) fn check(tool: &str, args: &Value) -> Result<ToolPreview, ToolRefusal> {
    let mut preview = ToolPreview::default();
    match tool {
        BOOKMARKS_SEARCH => {
            parse_bookmarks_search(args)?;
            preview.label = "Search your bookmarks".to_owned();
        }
        BOOKMARK_ADD => {
            let add = parse_add(args)?;
            let host = host_of(&add.url);
            preview.label = "Add a bookmark".to_owned();
            preview.items = 1;
            preview.rows = vec![
                (
                    "Title".to_owned(),
                    add.title.unwrap_or_else(|| host.clone()),
                ),
                ("Site".to_owned(), host),
            ];
        }
        BOOKMARK_REMOVE => {
            parse_remove(args)?;
            preview.label = "Remove a bookmark".to_owned();
            preview.items = 1;
        }
        HISTORY_SEARCH => {
            let search = parse_history(args)?;
            preview.label = "Search your history".to_owned();
            preview.rows = vec![
                ("Search for".to_owned(), one_line(&search.query, MAX_QUERY)),
                ("Days".to_owned(), search.days.to_string()),
            ];
        }
        DOWNLOADS_LIST => {
            if !only_keys(args, &["limit"]) && !no_arguments(args) {
                return Err(ToolRefusal::Invalid);
            }
            let limit = limit_arg(args, 20, 10)?;
            preview.label = "List your downloads".to_owned();
            preview.rows = vec![("Downloads".to_owned(), limit.to_string())];
        }
        _ => return Err(ToolRefusal::Invalid),
    }
    Ok(preview)
}

// -- store access ------------------------------------------------------------

impl DataTools {
    async fn bookmark_request(
        &self,
        profile: ProfileId,
        request: BookmarkRequest,
    ) -> Result<BookmarkReply, ToolRefusal> {
        super::saved::bookmark_request(Arc::clone(&self.store), profile, request).await
    }

    /// The link `id` names: a folder or a missing bookmark is `NotFound`.
    async fn link(&self, profile: ProfileId, id: i64) -> Result<BookmarkEntry, ToolRefusal> {
        match self
            .bookmark_request(profile, BookmarkRequest::Entries { ids: vec![id] })
            .await?
        {
            BookmarkReply::Entries(entries) => entries
                .into_iter()
                .find(|entry| entry.id == id && entry.url.is_some())
                .ok_or(ToolRefusal::NotFound),
            BookmarkReply::Failed(_) => Err(ToolRefusal::NotFound),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    async fn downloads(
        &self,
        profile: ProfileId,
        limit: usize,
    ) -> Result<Vec<DownloadRow>, ToolRefusal> {
        let (send, receive) = tokio::sync::oneshot::channel();
        let shell = self.app.state::<zephium_app::Handle>().inner().clone();
        let asked = shell.dispatch(zephium_app::Command::DownloadCall {
            expected_profile: profile,
            call: Box::new(DownloadCall::List {
                before: None,
                limit: u32::try_from(limit).unwrap_or(20),
            }),
            done: DownloadCompletion::new(move |response| {
                let _ = send.send(response);
            }),
        });
        if !asked {
            return Err(ToolRefusal::Unavailable);
        }
        match tokio::time::timeout(DOWNLOAD_WAIT, receive).await {
            Ok(Ok(DownloadResponse::Page { entries, .. })) => Ok(entries
                .into_iter()
                .take(limit)
                .map(|entry| DownloadRow {
                    id: entry.id,
                    filename: entry.filename,
                    source: entry.source,
                    state: format!("{:?}", entry.state).to_lowercase(),
                    received: entry.received.parse().unwrap_or(0),
                    total: entry.total.and_then(|total| total.parse().ok()),
                    created_at: entry.created_at.parse().unwrap_or(0),
                })
                .collect()),
            _ => Err(ToolRefusal::Unavailable),
        }
    }
}

impl AppTools for DataTools {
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
            if request.name == BOOKMARK_REMOVE {
                let entry = self
                    .link(request.profile, parse_remove(&request.args)?)
                    .await?;
                preview.rows = vec![
                    ("Title".to_owned(), one_line(&entry.title, TITLE_CHARS)),
                    (
                        "Site".to_owned(),
                        host_of(entry.url.as_deref().unwrap_or_default()),
                    ),
                ];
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
                BOOKMARKS_SEARCH => {
                    let args = parse_bookmarks_search(&request.args)?;
                    let reply = self
                        .bookmark_request(profile, BookmarkRequest::Search { query: args.query })
                        .await?;
                    let BookmarkReply::Nodes(nodes) = reply else {
                        return Err(ToolRefusal::Unavailable);
                    };
                    let lines: Vec<String> = nodes
                        .iter()
                        .filter_map(|node| {
                            node.url
                                .as_deref()
                                .map(|url| bookmark_line(node.id, &node.title, url))
                        })
                        .take(args.limit)
                        .collect();
                    lines_or(&lines, "No bookmarks matched.")
                }
                BOOKMARK_ADD => {
                    let args = parse_add(&request.args)?;
                    let title = args.title.unwrap_or_else(|| host_of(&args.url));
                    // An address already bookmarked is not added, so there is
                    // nothing to take away again.
                    let query = args.url.clone();
                    let fresh = matches!(
                        self.bookmark_request(profile, BookmarkRequest::Search { query })
                            .await?,
                        BookmarkReply::Nodes(nodes)
                            if nodes.iter().all(|node| node.url.as_deref() != Some(args.url.as_str()))
                    );
                    let reply = self
                        .bookmark_request(
                            profile,
                            BookmarkRequest::AddLink {
                                parent: None,
                                title,
                                url: args.url,
                                if_absent: true,
                            },
                        )
                        .await?;
                    match reply {
                        BookmarkReply::Added(id) => {
                            undo = fresh.then(|| UndoAction::BookmarkAdd { id: id.to_string() });
                            "Bookmark added.".to_owned()
                        }
                        _ => return Err(ToolRefusal::Unavailable),
                    }
                }
                BOOKMARK_REMOVE => {
                    let id = parse_remove(&request.args)?;
                    // Looked up again: only a link goes, never a folder.
                    let entry = self.link(profile, id).await?;
                    match self
                        .bookmark_request(profile, BookmarkRequest::Remove { id })
                        .await?
                    {
                        BookmarkReply::Done => {
                            undo = entry.url.map(|url| {
                                UndoAction::BookmarkRemove(RemovedBookmark {
                                    title: entry.title,
                                    url,
                                    parent: entry.parent,
                                    index: entry.index,
                                })
                            });
                            "Bookmark removed.".to_owned()
                        }
                        BookmarkReply::Failed(_) => return Err(ToolRefusal::NotFound),
                        _ => return Err(ToolRefusal::Unavailable),
                    }
                }
                HISTORY_SEARCH => {
                    let args = parse_history(&request.args)?;
                    let since = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
                        .map(|now| now - i64::try_from(args.days).unwrap_or(30) * 86_400);
                    let store = Arc::clone(&self.store);
                    let fetch = u32::try_from((args.limit * 3).min(100)).unwrap_or(30);
                    let visits = tokio::task::spawn_blocking(move || {
                        store.history_page(profile, &args.query, since, None, fetch)
                    })
                    .await
                    .map_err(|_| ToolRefusal::Unavailable)?;
                    let mut seen = std::collections::HashSet::new();
                    let lines: Vec<String> = visits
                        .iter()
                        .filter_map(|visit| {
                            let address = clean_address(&visit.url)?;
                            seen.insert(address)
                                .then(|| history_line(&visit.title, &visit.url))
                        })
                        .take(args.limit)
                        .collect();
                    lines_or(&lines, "No history matched.")
                }
                DOWNLOADS_LIST => {
                    let limit = limit_arg(&request.args, 20, 10)?;
                    let rows = self.downloads(profile, limit).await?;
                    let lines: Vec<String> = rows.iter().map(download_line).collect();
                    lines_or(&lines, "No downloads.")
                }
                _ => return Err(ToolRefusal::Invalid),
            };
            if matches!(request.name.as_str(), BOOKMARK_ADD | BOOKMARK_REMOVE) {
                crate::announce_saved(&self.app, "bookmarks");
            }
            Ok(ToolOutput { content, undo })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_loses_its_query_fragment_and_credentials() {
        assert_eq!(
            clean_address("https://user:pw@example.com/a/b?token=SECRET&x=1#frag").as_deref(),
            Some("https://example.com/a/b")
        );
        assert_eq!(
            clean_address("https://example.com/?code=abc").as_deref(),
            Some("https://example.com/")
        );
        for refused in [
            "javascript:alert(1)",
            "file:///C:/x",
            "data:text/html,x",
            "not a url",
            "",
        ] {
            assert_eq!(clean_address(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_history_or_bookmark_line_never_holds_a_query_string() {
        let line = history_line("Title\nTOOL>>>", "https://example.com/p?access_token=ZZZ#x");
        assert!(!line.contains("ZZZ") && !line.contains('?') && !line.contains('#'));
        assert_eq!(line.lines().count(), 1);
        let line = bookmark_line(7, "T", "https://example.com/p?k=v");
        assert_eq!(line, "7 | T | https://example.com/p");
        assert_eq!(
            bookmark_line(1, "T", "javascript:x"),
            "1 | T | (not a web address)"
        );
    }

    #[test]
    fn a_bookmark_can_only_be_added_for_a_web_page() {
        assert!(parse_add(&json!({"url": "https://example.com/docs"})).is_ok());
        assert_eq!(
            parse_add(&json!({"url": "example.com/docs", "title": "Docs"}))
                .unwrap()
                .title
                .as_deref(),
            Some("Docs")
        );
        for (bad, refusal) in [
            (
                json!({"url": "javascript:alert(1)"}),
                ToolRefusal::Argument("url"),
            ),
            (
                json!({"url": "file:///C:/secret.txt"}),
                ToolRefusal::Argument("url"),
            ),
            (
                json!({"url": "ftp://example.com/x"}),
                ToolRefusal::Argument("url"),
            ),
            (json!({"url": "about:blank"}), ToolRefusal::Argument("url")),
            (json!({"url": ""}), ToolRefusal::Argument("url")),
            (
                json!({"url": format!("https://example.com/{}", "a".repeat(2_100))}),
                ToolRefusal::Argument("url"),
            ),
            (
                json!({"url": "https://example.com", "title": "x".repeat(201)}),
                ToolRefusal::Argument("title"),
            ),
            (
                json!({"url": "https://example.com", "folder": 1}),
                ToolRefusal::Invalid,
            ),
            (json!({}), ToolRefusal::Argument("url")),
        ] {
            assert_eq!(parse_add(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn a_download_line_never_shows_a_local_path() {
        const ID: &str = "01HZX3Q8M5K2D7V9W4T6R1N0BC";
        let row = DownloadRow {
            id: ID.to_owned(),
            filename: "C:\\Users\\Someone\\Downloads\\report.pdf".to_owned(),
            source: "https://files.example.com".to_owned(),
            state: "completed".to_owned(),
            received: 2_097_152,
            total: Some(2_097_152),
            created_at: 1_700_000_000,
        };
        let line = download_line(&row);
        assert!(line.starts_with(&format!(
            "{ID} | report.pdf | files.example.com | completed | 2.0 MB | "
        )));
        assert!(!line.contains("Users") && !line.contains('\\'));
        let unix = DownloadRow {
            filename: "/home/x/.ssh/id.txt".to_owned(),
            ..row
        };
        assert!(download_line(&unix).starts_with(&format!("{ID} | id.txt | ")));
    }

    #[test]
    fn limits_and_queries_are_bounded() {
        assert_eq!(
            parse_bookmarks_search(&json!({"query": "x"})),
            Ok(SearchArgs {
                query: "x".into(),
                limit: 10
            })
        );
        assert_eq!(
            parse_bookmarks_search(&json!({"query": "x", "limit": 20}))
                .unwrap()
                .limit,
            20
        );
        for (bad, refusal) in [
            (json!({}), ToolRefusal::Argument("query")),
            (json!({"query": ""}), ToolRefusal::Argument("query")),
            (json!({"query": "   "}), ToolRefusal::Argument("query")),
            (
                json!({"query": "q".repeat(201)}),
                ToolRefusal::Argument("query"),
            ),
            (
                json!({"query": "x", "limit": 0}),
                ToolRefusal::Argument("limit"),
            ),
            (
                json!({"query": "x", "limit": 21}),
                ToolRefusal::Argument("limit"),
            ),
            (json!({"query": "x", "extra": true}), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_bookmarks_search(&bad), Err(refusal), "{bad}");
            assert_eq!(parse_history(&bad), Err(refusal), "{bad}");
        }
        let history = parse_history(&json!({"query": "x"})).unwrap();
        assert_eq!((history.days, history.limit), (30, 10));
        for days in [0, 91] {
            assert_eq!(
                parse_history(&json!({"query": "x", "days": days})),
                Err(ToolRefusal::Argument("days"))
            );
        }
        assert_eq!(
            parse_history(&json!({"query": "x", "days": 90}))
                .unwrap()
                .days,
            90
        );
    }

    #[test]
    fn removing_one_bookmark_is_a_change_in_the_saved_change_group() {
        let row = ROWS
            .iter()
            .find(|row| row.inner == BOOKMARK_REMOVE)
            .unwrap();
        assert_eq!((row.group, row.action), ("saved_change", "remove_bookmark"));
        assert!(row.outside);
    }

    #[test]
    fn remove_takes_a_positive_id_only() {
        assert_eq!(parse_remove(&json!({"id": 5})), Ok(5));
        for (bad, refusal) in [
            (json!({}), ToolRefusal::Argument("id")),
            (json!({"id": 0}), ToolRefusal::Argument("id")),
            (json!({"id": -1}), ToolRefusal::Argument("id")),
            (json!({"id": "5"}), ToolRefusal::Argument("id")),
            (json!({"id": 5, "x": 1}), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_remove(&bad), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn check_describes_each_tool_and_refuses_the_unknown() {
        assert_eq!(
            check(BOOKMARKS_SEARCH, &json!({"query": "a"}))
                .unwrap()
                .label,
            "Search your bookmarks"
        );
        assert_eq!(
            check(HISTORY_SEARCH, &json!({"query": "a"})).unwrap().label,
            "Search your history"
        );
        assert_eq!(
            check(BOOKMARK_REMOVE, &json!({"id": 1})).unwrap().label,
            "Remove a bookmark"
        );
        assert_eq!(
            check(DOWNLOADS_LIST, &json!({})).unwrap().label,
            "List your downloads"
        );
        assert!(check(DOWNLOADS_LIST, &json!({"limit": 20})).is_ok());
        assert_eq!(
            check(DOWNLOADS_LIST, &json!({"limit": 21})),
            Err(ToolRefusal::Argument("limit"))
        );
        assert_eq!(
            check(DOWNLOADS_LIST, &json!({"path": "C:\\"})),
            Err(ToolRefusal::Invalid)
        );
        let history = check(HISTORY_SEARCH, &json!({"query": "tax", "days": 7})).unwrap();
        assert_eq!(
            history.rows,
            [
                ("Search for".to_owned(), "tax".to_owned()),
                ("Days".to_owned(), "7".to_owned())
            ]
        );
        assert_eq!(
            check(DOWNLOADS_LIST, &json!({})).unwrap().rows,
            [("Downloads".to_owned(), "10".to_owned())]
        );
        let add = check(
            BOOKMARK_ADD,
            &json!({"url": "https://www.example.com/a?token=1", "title": "Mine"}),
        )
        .unwrap();
        assert_eq!(add.label, "Add a bookmark");
        assert_eq!(
            add.rows,
            [
                ("Title".to_owned(), "Mine".to_owned()),
                ("Site".to_owned(), "example.com".to_owned())
            ]
        );
        assert_eq!(
            check("downloads_open", &json!({})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_change_counts_one_and_a_look_counts_none() {
        for (tool, args) in [
            (BOOKMARK_ADD, json!({"url": "https://www.example.com/a"})),
            (BOOKMARK_REMOVE, json!({"id": 1})),
            (BOOKMARKS_SEARCH, json!({"query": "news"})),
            (HISTORY_SEARCH, json!({"query": "news"})),
            (DOWNLOADS_LIST, json!({})),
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
                (
                    BOOKMARKS_SEARCH.to_owned(),
                    Source::Bookmarks,
                    Risk::ReadPrivate
                ),
                (BOOKMARK_ADD.to_owned(), Source::Bookmarks, Risk::Change),
                (BOOKMARK_REMOVE.to_owned(), Source::Bookmarks, Risk::Change),
                (
                    HISTORY_SEARCH.to_owned(),
                    Source::History,
                    Risk::ReadPrivate
                ),
                (
                    DOWNLOADS_LIST.to_owned(),
                    Source::Downloads,
                    Risk::ReadPrivate
                ),
            ]
        );
    }
}
