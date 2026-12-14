//! Fork (T-953): IPC contract for the Reading List.

use serde::{Deserialize, Serialize};
use specta::Type;
use zephium_core::reading_list::{MAX_READING_LIST_TITLE_BYTES, MAX_READING_LIST_URL_BYTES};

/// One request from the Reading List tool or page/tab menus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReadingListCall {
    List,
    Add { url: String, title: String },
    MarkRead { id: String, read: bool },
    Remove { id: String },
}

impl ReadingListCall {
    pub fn validate(&self) -> bool {
        match self {
            Self::List => true,
            Self::Add { url, title } => {
                !url.is_empty()
                    && url.len() <= MAX_READING_LIST_URL_BYTES
                    && !url.as_bytes().contains(&0)
                    && title.len() <= MAX_READING_LIST_TITLE_BYTES
                    && !title.as_bytes().contains(&0)
                    && url::Url::parse(url).is_ok_and(|target| {
                        target.as_str().len() <= MAX_READING_LIST_URL_BYTES
                            && zephium_core::navigation::is_allowed(&target)
                    })
            }
            Self::MarkRead { id, .. } | Self::Remove { id } => id
                .parse::<i64>()
                .is_ok_and(|parsed| parsed > 0 && parsed.to_string() == *id),
        }
    }
}

/// One reading list entry sent to the frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ReadingListItemView {
    pub id: String,
    pub url: String,
    pub title: String,
    /// Unix timestamp in milliseconds, as a decimal string.
    pub added_at: String,
    /// Unix timestamp in milliseconds when marked read, or `None` if unread.
    pub read_at: Option<String>,
    pub icon: Option<crate::IconRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadingListError {
    Invalid,
    Capacity,
    NotFound,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadingListResponse {
    List { items: Vec<ReadingListItemView> },
    Added { item: ReadingListItemView },
    Marked,
    Removed,
    Error { error: ReadingListError },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_list_call_validation() {
        assert!(ReadingListCall::List.validate());
        assert!(ReadingListCall::Add {
            url: "https://example.com/post".into(),
            title: "A Post".into(),
        }
        .validate());
        assert!(!ReadingListCall::Add {
            url: "javascript:alert(1)".into(),
            title: "Bad".into(),
        }
        .validate());
        assert!(!ReadingListCall::Add {
            url: "".into(),
            title: "Empty".into(),
        }
        .validate());
        assert!(ReadingListCall::MarkRead {
            id: "12".into(),
            read: true,
        }
        .validate());
        assert!(!ReadingListCall::MarkRead {
            id: "0".into(),
            read: true,
        }
        .validate());
        assert!(ReadingListCall::Remove { id: "12".into() }.validate());
        assert!(!ReadingListCall::Remove { id: "-5".into() }.validate());
    }
}
