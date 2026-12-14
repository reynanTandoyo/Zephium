//! Fork (T-954): domain types and bounds for auto-archived idle tabs.

use crate::ids::{ProfileId, SpaceId};

/// Maximum archived tabs kept per profile; oldest rows are dropped on insert.
pub const MAX_ARCHIVED_TABS_PER_PROFILE: usize = 2000;

/// Maximum UTF-8 byte length of an archived tab URL.
pub const MAX_ARCHIVE_URL_BYTES: usize = 8 * 1024;

/// Maximum UTF-8 byte length of an archived tab title.
pub const MAX_ARCHIVE_TITLE_BYTES: usize = 512;

/// Maximum UTF-8 byte length of an archive search query.
pub const MAX_ARCHIVE_QUERY_BYTES: usize = 512;

/// Maximum number of archived tabs returned in one list request.
pub const MAX_ARCHIVE_LIST_LIMIT: u16 = 200;

/// One archived tab row stored in `fork.sqlite` (`archived_tabs`, `FORK_META` v14).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchivedTabRecord {
    pub id: i64,
    pub profile: ProfileId,
    pub space: SpaceId,
    pub url: String,
    pub title: String,
    /// Unix timestamp in milliseconds when the tab was archived.
    pub archived_at: i64,
}

/// Truncates a title safely at a UTF-8 char boundary and strips NUL bytes.
pub fn sanitize_title(raw: &str) -> String {
    let cleaned: String = raw.chars().filter(|&c| c != '\0').collect();
    if cleaned.len() <= MAX_ARCHIVE_TITLE_BYTES {
        return cleaned;
    }
    let mut end = MAX_ARCHIVE_TITLE_BYTES;
    while end > 0 && !cleaned.is_char_boundary(end) {
        end -= 1;
    }
    cleaned[..end].to_string()
}
