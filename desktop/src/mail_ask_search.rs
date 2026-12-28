//! Fork-owned: the Mail work behind the AI tool `mail_search_server` (T-1358,
//! `docs/fork-ai-tools.md`). A child module of `mail.rs`. It searches with the
//! engine call `mail_search` uses, under the same permits (`SEARCH_ADMISSION`),
//! so a slow server never holds up opening a message.

use std::collections::HashSet;

use tokio::time::Instant;

use super::ask_tools::AskHeader;
use super::*;

/// The whole call, over all folders.
const DEADLINE: Duration = Duration::from_secs(60);
/// Most folders one call without a folder searches.
const MAX_FOLDERS: usize = 40;
/// Hits of one folder the engine reads (`ImapSession::search`).
const MAX_ENGINE_HITS: usize = zephium_mail::limits::MAX_PAGE as usize;

/// A checked search.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ServerSearch {
    pub(crate) account: String,
    /// `None` searches every folder but Trash, Junk and Drafts.
    pub(crate) folder: Option<String>,
    /// In the words of the engine's search (`zephium_mail::search_query`).
    pub(crate) query: String,
    /// The engine has no search for the next three, so they are filtered from
    /// the found headers.
    pub(crate) has_attachment: bool,
    pub(crate) flagged: bool,
    pub(crate) unread_only: bool,
}

#[derive(Debug, Default)]
pub(crate) struct ServerFound {
    /// Newest first, one row per message.
    pub(crate) headers: Vec<AskHeader>,
    /// A folder had more hits than the engine reads.
    pub(crate) capped: bool,
    /// Folders not searched: failed, past the limit or out of time.
    pub(crate) unsearched: usize,
    pub(crate) timed_out: bool,
}

/// The order the folders are searched in; `None` leaves the folder out.
fn rank(role: &str) -> Option<u8> {
    match FolderRole::parse(role) {
        FolderRole::Inbox => Some(0),
        FolderRole::Archive => Some(1),
        FolderRole::Sent => Some(2),
        FolderRole::Other => Some(3),
        FolderRole::Drafts | FolderRole::Trash | FolderRole::Junk => None,
    }
}

fn wanted(search: &ServerSearch, header: &MessageHeader) -> bool {
    (!search.has_attachment || header.has_attachments)
        && (!search.flagged || header.flags.flagged)
        && (!search.unread_only || !header.flags.seen)
}

async fn folders_of(search: &ServerSearch, account: &str) -> Result<Vec<String>, MailError> {
    if let Some(folder) = &search.folder {
        return Ok(vec![folder.clone()]);
    }
    let id = account.to_owned();
    let mut folders: Vec<(u8, String)> = db(move |cache| cache.folders(&id))
        .await?
        .into_iter()
        .filter(|record| record.selectable)
        .filter_map(|record| rank(&record.role).map(|rank| (rank, record.path)))
        .collect();
    folders.sort_by_key(|(rank, _)| *rank);
    if folders.is_empty() {
        return Err(MailError::NotFound);
    }
    Ok(folders.into_iter().map(|(_, path)| path).collect())
}

async fn find(search: &ServerSearch) -> Result<ServerFound, MailError> {
    let deadline = Instant::now() + DEADLINE;
    if !mail::id_ok(&search.account) {
        return Err(MailError::InvalidInput);
    }
    if let Some(folder) = &search.folder {
        folder_path_input(folder)?;
    }
    let account = load_account(&search.account).await?;
    let folders = folders_of(search, &account.id).await?;
    let mut found = ServerFound {
        unsearched: folders.len().saturating_sub(MAX_FOLDERS),
        ..ServerFound::default()
    };
    let total = folders.len().min(MAX_FOLDERS);
    let mut seen = HashSet::new();
    let (mut searched, mut failed) = (0, None);
    for (index, folder) in folders.iter().take(MAX_FOLDERS).enumerate() {
        let engine = &runtime().engine;
        let turn = engine.search(&account, folder, &search.query);
        match tokio::time::timeout_at(deadline, turn).await {
            Err(_) => {
                found.timed_out = true;
                found.unsearched += total - index;
                break;
            }
            // The person stopped the search, or another one holds its turn.
            Ok(Err(MailError::Busy)) => return Err(MailError::Busy),
            Ok(Err(error)) => {
                failed = Some(error);
                found.unsearched += 1;
            }
            Ok(Ok(hits)) => {
                searched += 1;
                found.capped |= hits.len() >= MAX_ENGINE_HITS;
                for header in hits.iter().filter(|header| wanted(search, header)) {
                    // Gmail shows one message in several folders.
                    if let Some(id) = &header.message_id {
                        if !seen.insert(id.clone()) {
                            continue;
                        }
                    }
                    found.headers.push(AskHeader {
                        account: account.id.clone(),
                        folder: folder.clone(),
                        uid: header.uid,
                        from: ask::ask_header(header).from,
                        subject: header.subject.clone(),
                        date: header.date,
                        unread: !header.flags.seen,
                    });
                }
            }
        }
    }
    match failed {
        Some(error) if searched == 0 => Err(error),
        _ => {
            found
                .headers
                .sort_by_key(|header| std::cmp::Reverse(header.date));
            Ok(found)
        }
    }
}

/// Searches on the mail server. A private window and Mail switched off refuse
/// before anything is read.
pub(crate) async fn ask_search_server(search: &ServerSearch) -> Result<ServerFound, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    let _permit = permit(&SEARCH_ADMISSION)?;
    let started = std::time::Instant::now();
    let outcome = find(search).await;
    log_ms("ask_search_server", outcome.is_ok(), started);
    outcome.map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inbox_comes_first_and_trash_junk_and_drafts_are_left_out() {
        assert!(rank("inbox") < rank("archive"));
        assert!(rank("archive") < rank("other"));
        for role in ["trash", "junk", "drafts"] {
            assert_eq!(rank(role), None, "{role}");
        }
    }
}
