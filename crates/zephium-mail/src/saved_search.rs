//! Fork-owned (T-701): searches the person saved as virtual folders in the
//! Mail sidebar. A saved search is a query (the same text and operators the
//! search field takes), a quick filter and whether it reads every folder.
//! Pure data: the desktop keeps the list in one app setting and the frame runs
//! the search again each time it is opened, so its results are always live.

use serde::{Deserialize, Serialize};

use crate::error::{MailError, Result};

/// Saved searches kept.
pub const MAX_SAVED_SEARCHES: usize = 30;
/// Characters of a saved search's name.
pub const MAX_SEARCH_NAME_CHARS: usize = 60;
/// Characters of its query.
pub const MAX_SEARCH_QUERY_CHARS: usize = 300;
/// Characters of its id (chosen by the frame).
pub const MAX_SEARCH_ID_CHARS: usize = 64;
/// Bytes of the stored list; the app-setting store refuses values above 64 KiB.
pub const MAX_SAVED_SEARCHES_BYTES: usize = 32 * 1024;

/// The quick filter a saved search applies to its results.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchFilter {
    /// Every message.
    #[default]
    All,
    /// Only unread conversations.
    Unread,
    /// Only flagged conversations.
    Flagged,
    /// Only conversations with an attachment.
    Attachments,
}

/// One saved search.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SavedSearch {
    /// Stable id, letters, digits, `-` and `_` only.
    pub id: String,
    /// The name shown in the sidebar.
    pub name: String,
    /// The search text; may be empty when the filter alone chooses.
    #[serde(default)]
    pub query: String,
    /// The quick filter.
    #[serde(default)]
    pub filter: SearchFilter,
    /// Reads every folder of every account, not only the inboxes.
    #[serde(default)]
    pub everywhere: bool,
}

fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= MAX_SEARCH_ID_CHARS
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn text_ok(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(char::is_control)
}

/// Cleans a list for saving: trims names and queries, refuses a bad id, an
/// empty or overlong name, a control character, a search that would choose
/// every message (no query and no filter) or the same id twice.
pub fn clean_searches(list: &[SavedSearch]) -> Result<Vec<SavedSearch>> {
    if list.len() > MAX_SAVED_SEARCHES {
        return Err(MailError::TooLarge);
    }
    let mut kept: Vec<SavedSearch> = Vec::with_capacity(list.len());
    for search in list {
        let name = search.name.trim();
        let query = search.query.trim();
        if !id_ok(&search.id)
            || name.is_empty()
            || !text_ok(name, MAX_SEARCH_NAME_CHARS)
            || !text_ok(query, MAX_SEARCH_QUERY_CHARS)
            || (query.is_empty() && search.filter == SearchFilter::All)
            || kept.iter().any(|known| known.id == search.id)
        {
            return Err(MailError::InvalidInput);
        }
        kept.push(SavedSearch {
            id: search.id.clone(),
            name: name.to_owned(),
            query: query.to_owned(),
            filter: search.filter,
            everywhere: search.everywhere,
        });
    }
    Ok(kept)
}

/// Reads the stored list; anything unreadable, oversized or invalid is an
/// empty list, never half a list.
pub fn parse_searches(json: &str) -> Vec<SavedSearch> {
    if json.len() > MAX_SAVED_SEARCHES_BYTES {
        return Vec::new();
    }
    serde_json::from_str::<Vec<SavedSearch>>(json)
        .ok()
        .and_then(|list| clean_searches(&list).ok())
        .unwrap_or_default()
}

/// Writes a cleaned list, refusing one over the size bound.
pub fn serialize_searches(list: &[SavedSearch]) -> Result<String> {
    let cleaned = clean_searches(list)?;
    let json = serde_json::to_string(&cleaned).map_err(|_| MailError::Internal)?;
    if json.len() > MAX_SAVED_SEARCHES_BYTES {
        return Err(MailError::TooLarge);
    }
    Ok(json)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(id: &str, name: &str, query: &str, filter: SearchFilter) -> SavedSearch {
        SavedSearch {
            id: id.to_owned(),
            name: name.to_owned(),
            query: query.to_owned(),
            filter,
            everywhere: false,
        }
    }

    #[test]
    fn searches_round_trip_cleaned() {
        let list = vec![
            search("s1", "  Unread work ", " from:boss ", SearchFilter::Unread),
            search("s-2", "Flagged", "", SearchFilter::Flagged),
        ];
        let json = serialize_searches(&list).unwrap();
        let back = parse_searches(&json);
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].name, "Unread work");
        assert_eq!(back[0].query, "from:boss");
        assert_eq!(back[1].filter, SearchFilter::Flagged);
        assert!(!back[1].everywhere);
    }

    #[test]
    fn bad_searches_are_refused_whole() {
        let ok = search("s1", "Name", "x", SearchFilter::All);
        for bad in [
            search("", "Name", "x", SearchFilter::All),
            search("s 1", "Name", "x", SearchFilter::All),
            search("s1", "  ", "x", SearchFilter::All),
            search("s1", "Line\nbreak", "x", SearchFilter::All),
            search(
                "s1",
                &"n".repeat(MAX_SEARCH_NAME_CHARS + 1),
                "x",
                SearchFilter::All,
            ),
            search(
                "s1",
                "Name",
                &"q".repeat(MAX_SEARCH_QUERY_CHARS + 1),
                SearchFilter::All,
            ),
            // Neither a query nor a filter: it would be every message.
            search("s1", "Name", " ", SearchFilter::All),
        ] {
            assert_eq!(
                clean_searches(&[ok.clone(), bad.clone()]),
                Err(MailError::InvalidInput),
                "{bad:?}"
            );
        }
        assert_eq!(
            clean_searches(&[ok.clone(), ok.clone()]),
            Err(MailError::InvalidInput)
        );
        let many: Vec<SavedSearch> = (0..=MAX_SAVED_SEARCHES)
            .map(|at| search(&format!("s{at}"), "Name", "x", SearchFilter::All))
            .collect();
        assert_eq!(clean_searches(&many), Err(MailError::TooLarge));
    }

    #[test]
    fn unreadable_stored_lists_are_empty() {
        assert!(parse_searches("not json").is_empty());
        assert!(parse_searches(r#"[{"id":"s1","name":"","query":"x"}]"#).is_empty());
        assert!(parse_searches(&" ".repeat(MAX_SAVED_SEARCHES_BYTES + 1)).is_empty());
        let old = r#"[{"id":"s1","name":"A","query":"x"}]"#;
        assert_eq!(parse_searches(old)[0].filter, SearchFilter::All);
    }
}
