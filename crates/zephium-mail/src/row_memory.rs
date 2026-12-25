//! List rows already read from the server, kept in memory only (T-1206). A
//! message never changes under its UID except for its flags, so a folder read
//! again needs the flags of the rows it knows and the headers of the new ones.
//! Rows carry previews (the start of a body), so nothing here is ever written
//! to disk.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::model::MessageHeader;

/// Rows remembered per folder, the newest ones: more than one page holds.
pub const MAX_ROWS_PER_FOLDER: usize = 300;

/// Folders remembered over all accounts, the most recently read ones.
pub const MAX_REMEMBERED_FOLDERS: usize = 32;

/// One remembered row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KnownRow {
    /// The row as it was read; its flags may be out of date.
    pub header: MessageHeader,
    /// True once the start of the body was read, even if it gave no text.
    pub previewed: bool,
}

/// The remembered rows of one folder, valid for one UIDVALIDITY.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FolderRows {
    /// The folder's UIDVALIDITY when the rows were read.
    pub uid_validity: u32,
    /// The rows by UID.
    pub rows: BTreeMap<u32, KnownRow>,
}

/// Remembered rows by account and folder.
#[derive(Debug, Default)]
pub struct RowMemory {
    folders: HashMap<(String, String), (u64, Arc<FolderRows>)>,
    clock: u64,
}

impl RowMemory {
    /// What is known of a folder.
    #[must_use]
    pub fn get(&self, account: &str, folder: &str) -> Option<Arc<FolderRows>> {
        self.folders
            .get(&(account.to_owned(), folder.to_owned()))
            .map(|(_, rows)| Arc::clone(rows))
    }

    /// Remembers rows read under `uid_validity`. Another UIDVALIDITY than
    /// before drops what was known; a row read without its preview never
    /// replaces a preview already known.
    pub fn store(
        &mut self,
        account: &str,
        folder: &str,
        uid_validity: u32,
        rows: impl IntoIterator<Item = KnownRow>,
    ) {
        self.clock += 1;
        let clock = self.clock;
        let (used, known) = self
            .folders
            .entry((account.to_owned(), folder.to_owned()))
            .or_default();
        *used = clock;
        let known = Arc::make_mut(known);
        if known.uid_validity != uid_validity {
            known.rows.clear();
            known.uid_validity = uid_validity;
        }
        for row in rows {
            let uid = row.header.uid;
            if row.previewed || !known.rows.get(&uid).is_some_and(|old| old.previewed) {
                known.rows.insert(uid, row);
            }
        }
        while known.rows.len() > MAX_ROWS_PER_FOLDER {
            known.rows.pop_first();
        }
        while self.folders.len() > MAX_REMEMBERED_FOLDERS {
            let oldest = self
                .folders
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else { break };
            self.folders.remove(&oldest);
        }
    }

    /// Forgets one account.
    pub fn forget(&mut self, account: &str) {
        self.folders.retain(|(id, _), _| id != account);
    }

    /// Forgets everything.
    pub fn clear(&mut self) {
        self.folders.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(uid: u32, snippet: Option<&str>) -> KnownRow {
        KnownRow {
            header: MessageHeader {
                uid,
                snippet: snippet.unwrap_or_default().to_owned(),
                ..MessageHeader::default()
            },
            previewed: snippet.is_some(),
        }
    }

    #[test]
    fn a_bare_row_never_replaces_a_known_preview() {
        let mut memory = RowMemory::default();
        memory.store("a", "INBOX", 1, [row(1, None), row(2, Some("two"))]);
        memory.store("a", "INBOX", 1, [row(1, Some("one")), row(2, None)]);
        let known = memory.get("a", "INBOX").unwrap();
        assert_eq!(known.rows[&1].header.snippet, "one");
        assert_eq!(known.rows[&2].header.snippet, "two");
    }

    #[test]
    fn a_new_uidvalidity_drops_the_rows() {
        let mut memory = RowMemory::default();
        memory.store("a", "INBOX", 1, [row(1, Some("old"))]);
        memory.store("a", "INBOX", 2, [row(9, None)]);
        let known = memory.get("a", "INBOX").unwrap();
        assert_eq!(known.uid_validity, 2);
        assert_eq!(known.rows.keys().copied().collect::<Vec<_>>(), [9]);
    }

    #[test]
    fn rows_and_folders_are_bounded_and_the_newest_stay() {
        let mut memory = RowMemory::default();
        let many = u32::try_from(MAX_ROWS_PER_FOLDER).unwrap() + 50;
        memory.store("a", "INBOX", 1, (1..=many).map(|uid| row(uid, None)));
        let known = memory.get("a", "INBOX").unwrap();
        assert_eq!(known.rows.len(), MAX_ROWS_PER_FOLDER);
        assert!(known.rows.contains_key(&many));
        assert!(!known.rows.contains_key(&1));
        for i in 0..MAX_REMEMBERED_FOLDERS {
            memory.store("a", &format!("F{i}"), 1, [row(1, None)]);
        }
        assert!(memory.get("a", "INBOX").is_none());
        assert!(memory.get("a", "F0").is_some());
    }

    #[test]
    fn forgetting_an_account_keeps_the_others() {
        let mut memory = RowMemory::default();
        memory.store("a", "INBOX", 1, [row(1, None)]);
        memory.store("b", "INBOX", 1, [row(1, None)]);
        memory.forget("a");
        assert!(memory.get("a", "INBOX").is_none());
        assert!(memory.get("b", "INBOX").is_some());
        memory.clear();
        assert!(memory.get("b", "INBOX").is_none());
    }
}
