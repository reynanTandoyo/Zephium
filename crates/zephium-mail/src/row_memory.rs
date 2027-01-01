//! List rows already read from the server, kept in memory only (T-1206). A
//! message never changes under its UID except for its flags, so a folder read
//! again needs the flags of the rows it knows and the headers of the new ones.
//! Rows carry previews (the start of a body), so nothing here is ever written
//! to disk.

use std::collections::{BTreeMap, HashMap, HashSet};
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
        let mut this_call = HashSet::new();
        for row in rows {
            let uid = row.header.uid;
            this_call.insert(uid);
            if row.previewed || !known.rows.get(&uid).is_some_and(|old| old.previewed) {
                known.rows.insert(uid, row);
            }
        }
        trim_rows(&mut known.rows, &this_call);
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

    /// Forgets the rows with a UID from `low` to `high` (both included) that
    /// are not in `listed`: they left the folder. Another UIDVALIDITY, an
    /// unknown folder or `low` above `high` changes nothing.
    pub fn forget_gone(
        &mut self,
        account: &str,
        folder: &str,
        uid_validity: u32,
        low: u32,
        high: u32,
        listed: &HashSet<u32>,
    ) {
        if low > high {
            return;
        }
        let key = (account.to_owned(), folder.to_owned());
        let Some((_, known)) = self.folders.get_mut(&key) else {
            return;
        };
        if known.uid_validity != uid_validity {
            return;
        }
        let gone: Vec<u32> = known
            .rows
            .range(low..=high)
            .map(|(uid, _)| *uid)
            .filter(|uid| !listed.contains(uid))
            .collect();
        if gone.is_empty() {
            return;
        }
        let known = Arc::make_mut(known);
        for uid in gone {
            known.rows.remove(&uid);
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

/// Drops the rows over `MAX_ROWS_PER_FOLDER`. The lowest rows that the call
/// which stored them did not read go first; only when every row was read by
/// that call do the lowest of them go.
fn trim_rows(rows: &mut BTreeMap<u32, KnownRow>, this_call: &HashSet<u32>) {
    let excess = rows.len().saturating_sub(MAX_ROWS_PER_FOLDER);
    if excess == 0 {
        return;
    }
    let mut victims: Vec<u32> = rows
        .keys()
        .filter(|uid| !this_call.contains(*uid))
        .take(excess)
        .copied()
        .collect();
    if victims.len() < excess {
        let rest = excess - victims.len();
        victims.extend(
            rows.keys()
                .filter(|uid| this_call.contains(*uid))
                .take(rest)
                .copied(),
        );
    }
    for uid in victims {
        rows.remove(&uid);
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

    #[test]
    fn the_rows_just_read_survive_the_bound() {
        let mut memory = RowMemory::default();
        let high = 1000 + u32::try_from(MAX_ROWS_PER_FOLDER).unwrap();
        memory.store("a", "INBOX", 1, (1001..=high).map(|uid| row(uid, None)));
        memory.store("a", "INBOX", 1, (1..=50).map(|uid| row(uid, None)));
        let known = memory.get("a", "INBOX").unwrap();
        assert_eq!(known.rows.len(), MAX_ROWS_PER_FOLDER);
        for uid in 1..=50 {
            assert!(known.rows.contains_key(&uid), "row {uid} was dropped");
        }
        assert!(!known.rows.contains_key(&1001));
        assert!(known.rows.contains_key(&1051));
        assert!(known.rows.contains_key(&high));
    }

    #[test]
    fn forget_gone_takes_out_only_the_missing_rows_in_range() {
        let mut memory = RowMemory::default();
        memory.store("a", "INBOX", 1, (1..=10).map(|uid| row(uid, None)));
        let listed: HashSet<u32> = [2, 3, 4, 8].into_iter().collect();
        memory.forget_gone("a", "INBOX", 1, 3, 6, &listed);
        let known = memory.get("a", "INBOX").unwrap();
        // 5 and 6 are in the range and not listed, so they go. 1, 7, 9 and 10
        // are outside the range, so they stay even though they are not listed.
        assert_eq!(
            known.rows.keys().copied().collect::<Vec<_>>(),
            [1, 2, 3, 4, 7, 8, 9, 10]
        );
    }

    #[test]
    fn forget_gone_does_nothing_for_another_uidvalidity_an_unknown_folder_or_a_bad_range() {
        let mut memory = RowMemory::default();
        memory.store("a", "INBOX", 1, (1..=10).map(|uid| row(uid, None)));
        let none = HashSet::new();
        memory.forget_gone("a", "INBOX", 2, 1, 10, &none);
        memory.forget_gone("a", "Sent", 1, 1, 10, &none);
        memory.forget_gone("a", "INBOX", 1, 10, 1, &none);
        let known = memory.get("a", "INBOX").unwrap();
        assert_eq!(known.uid_validity, 1);
        assert_eq!(known.rows.len(), 10);
        assert!(memory.get("a", "Sent").is_none());
    }

    #[test]
    fn forget_gone_keeps_the_same_arc_when_no_row_goes() {
        let mut memory = RowMemory::default();
        memory.store("a", "INBOX", 1, (1..=10).map(|uid| row(uid, None)));
        let before = memory.get("a", "INBOX").unwrap();
        let all_listed: HashSet<u32> = (1..=10).collect();
        memory.forget_gone("a", "INBOX", 1, 1, 10, &all_listed);
        let after = memory.get("a", "INBOX").unwrap();
        assert!(Arc::ptr_eq(&before, &after));
        assert_eq!(before.rows.len(), 10);
        memory.forget_gone("a", "INBOX", 1, 1, 10, &HashSet::new());
        let gone = memory.get("a", "INBOX").unwrap();
        assert!(gone.rows.is_empty());
        assert_eq!(before.rows.len(), 10);
    }
}
