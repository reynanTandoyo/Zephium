//! Fork (T-954): IPC contract for the searchable auto-archived tabs list.

use serde::{Deserialize, Serialize};
use specta::Type;
use zephium_core::archive::{MAX_ARCHIVE_LIST_LIMIT, MAX_ARCHIVE_QUERY_BYTES};

/// One request from the History surface's Archived tabs section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArchiveCall {
    List { query: String, limit: u16 },
    Restore { id: String },
    Remove { id: String },
    Clear,
}

impl ArchiveCall {
    pub fn validate(&self) -> bool {
        match self {
            Self::List { query, limit } => {
                query.len() <= MAX_ARCHIVE_QUERY_BYTES
                    && !query.as_bytes().contains(&0)
                    && *limit > 0
                    && *limit <= MAX_ARCHIVE_LIST_LIMIT
            }
            Self::Restore { id } | Self::Remove { id } => id
                .parse::<i64>()
                .is_ok_and(|parsed| parsed > 0 && parsed.to_string() == *id),
            Self::Clear => true,
        }
    }
}

/// One archived tab row sent to the frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ArchivedTabView {
    pub id: String,
    pub space: String,
    pub url: String,
    pub title: String,
    /// Unix timestamp in milliseconds, as a decimal string.
    pub archived_at: String,
    pub icon: Option<crate::IconRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveError {
    Invalid,
    Capacity,
    NotFound,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArchiveResponse {
    List { items: Vec<ArchivedTabView> },
    Restored,
    Removed,
    Cleared,
    Error { error: ArchiveError },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_call_validation() {
        assert!(ArchiveCall::List {
            query: "rust".into(),
            limit: 50
        }
        .validate());
        assert!(!ArchiveCall::List {
            query: "rust".into(),
            limit: 0
        }
        .validate());
        assert!(!ArchiveCall::List {
            query: "rust".into(),
            limit: MAX_ARCHIVE_LIST_LIMIT + 1
        }
        .validate());
        assert!(!ArchiveCall::List {
            query: "x".repeat(MAX_ARCHIVE_QUERY_BYTES + 1),
            limit: 10
        }
        .validate());
        assert!(ArchiveCall::Restore { id: "42".into() }.validate());
        assert!(!ArchiveCall::Restore { id: "0".into() }.validate());
        assert!(!ArchiveCall::Restore { id: "-1".into() }.validate());
        assert!(!ArchiveCall::Restore { id: "042".into() }.validate());
        assert!(ArchiveCall::Remove { id: "7".into() }.validate());
        assert!(ArchiveCall::Clear.validate());
    }
}
