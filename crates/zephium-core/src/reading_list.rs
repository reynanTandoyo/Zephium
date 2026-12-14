//! Fork (T-953): domain types and bounds for the Reading List.

use crate::ids::ProfileId;

/// Maximum reading list items kept per profile; oldest rows are dropped on insert.
pub const MAX_READING_LIST_ITEMS_PER_PROFILE: usize = 1000;

/// Maximum UTF-8 byte length of a reading list URL.
pub const MAX_READING_LIST_URL_BYTES: usize = 8 * 1024;

/// Maximum UTF-8 byte length of a reading list title.
pub const MAX_READING_LIST_TITLE_BYTES: usize = 512;

/// One reading list entry stored in `fork.sqlite` (`reading_list`, `FORK_META` v15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadingListItem {
    pub id: i64,
    pub profile: ProfileId,
    pub url: String,
    pub title: String,
    /// Unix timestamp in milliseconds when the item was added.
    pub added_at: i64,
    /// Unix timestamp in milliseconds when marked read, or `None` if unread.
    pub read_at: Option<i64>,
}

/// Truncates a title safely at a UTF-8 char boundary and strips NUL bytes.
pub fn sanitize_title(raw: &str) -> String {
    let cleaned: String = raw.chars().filter(|&c| c != '\0').collect();
    if cleaned.len() <= MAX_READING_LIST_TITLE_BYTES {
        return cleaned;
    }
    let mut end = MAX_READING_LIST_TITLE_BYTES;
    while end > 0 && !cleaned.is_char_boundary(end) {
        end -= 1;
    }
    cleaned[..end].to_string()
}
