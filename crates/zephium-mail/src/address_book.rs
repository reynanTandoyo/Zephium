//! Fork-owned (T-703): contacts the person saved by hand. They are suggested
//! first when a recipient is typed, before addresses learned from cached
//! mail. Pure data: the desktop keeps the list in one app setting.

use serde::{Deserialize, Serialize};

use crate::error::{MailError, Result};
use crate::model::email_ok;

/// Saved contacts kept.
pub const MAX_SAVED_CONTACTS: usize = 500;
/// Characters of a contact's name.
pub const MAX_CONTACT_NAME_CHARS: usize = 100;
/// Bytes of the stored list; the app-setting store refuses values above 64 KiB.
pub const MAX_CONTACTS_BYTES: usize = 56 * 1024;

/// One saved contact.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SavedContact {
    /// The name shown with the address, if any.
    #[serde(default)]
    pub name: Option<String>,
    /// The address.
    pub email: String,
}

/// Cleans a list for saving: trims, drops blank names, refuses a bad address
/// or a name with a control character, and keeps the first of two entries
/// with the same address (case-insensitive).
pub fn clean_contacts(list: &[SavedContact]) -> Result<Vec<SavedContact>> {
    if list.len() > MAX_SAVED_CONTACTS {
        return Err(MailError::TooLarge);
    }
    let mut kept: Vec<SavedContact> = Vec::with_capacity(list.len());
    for contact in list {
        let email = contact.email.trim();
        if !email_ok(email) {
            return Err(MailError::InvalidInput);
        }
        let name = contact
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        if let Some(name) = name {
            if name.chars().count() > MAX_CONTACT_NAME_CHARS || name.chars().any(char::is_control) {
                return Err(MailError::InvalidInput);
            }
        }
        if kept
            .iter()
            .any(|known| known.email.eq_ignore_ascii_case(email))
        {
            continue;
        }
        kept.push(SavedContact {
            name: name.map(str::to_owned),
            email: email.to_owned(),
        });
    }
    Ok(kept)
}

/// Reads the stored list; anything unreadable, oversized or invalid is an
/// empty list, never half a list.
pub fn parse_contacts(json: &str) -> Vec<SavedContact> {
    if json.len() > MAX_CONTACTS_BYTES {
        return Vec::new();
    }
    serde_json::from_str::<Vec<SavedContact>>(json)
        .ok()
        .and_then(|list| clean_contacts(&list).ok())
        .unwrap_or_default()
}

/// Writes a cleaned list, refusing one over the size bound.
pub fn serialize_contacts(list: &[SavedContact]) -> Result<String> {
    let cleaned = clean_contacts(list)?;
    let json = serde_json::to_string(&cleaned).map_err(|_| MailError::Internal)?;
    if json.len() > MAX_CONTACTS_BYTES {
        return Err(MailError::TooLarge);
    }
    Ok(json)
}

/// Saved contacts whose name or address starts a word with `prefix`
/// (case-insensitive), in list order, at most `limit`.
pub fn suggest<'a>(list: &'a [SavedContact], prefix: &str, limit: usize) -> Vec<&'a SavedContact> {
    let wanted = prefix.trim().to_lowercase();
    if wanted.is_empty() {
        return Vec::new();
    }
    let starts_a_word = |text: &str| {
        let lower = text.to_lowercase();
        lower.starts_with(&wanted)
            || lower
                .split(|c: char| c.is_whitespace() || matches!(c, '.' | '@' | '-' | '_'))
                .any(|word| word.starts_with(&wanted))
    };
    list.iter()
        .filter(|contact| {
            starts_a_word(&contact.email) || contact.name.as_deref().is_some_and(starts_a_word)
        })
        .take(limit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(name: Option<&str>, email: &str) -> SavedContact {
        SavedContact {
            name: name.map(str::to_owned),
            email: email.to_owned(),
        }
    }

    #[test]
    fn a_list_is_trimmed_deduplicated_and_checked() {
        let cleaned = clean_contacts(&[
            contact(Some("  Ann Example "), " ann@example.org "),
            contact(Some(" "), "bob@example.org"),
            contact(None, "ANN@example.org"),
        ])
        .unwrap();
        assert_eq!(
            cleaned,
            [
                contact(Some("Ann Example"), "ann@example.org"),
                contact(None, "bob@example.org"),
            ]
        );
        assert_eq!(
            clean_contacts(&[contact(None, "not an address")]),
            Err(MailError::InvalidInput)
        );
        assert_eq!(
            clean_contacts(&[contact(Some("a\nBcc: x"), "a@example.org")]),
            Err(MailError::InvalidInput)
        );
        let many = vec![contact(None, "a@example.org"); MAX_SAVED_CONTACTS + 1];
        assert_eq!(clean_contacts(&many), Err(MailError::TooLarge));
    }

    #[test]
    fn the_stored_list_round_trips_and_a_broken_one_reads_as_empty() {
        let list = [contact(Some("Ann"), "ann@example.org")];
        let json = serialize_contacts(&list).unwrap();
        assert_eq!(parse_contacts(&json), list);
        assert!(parse_contacts("{not json").is_empty());
        assert!(parse_contacts(r#"[{"email":"bad"}]"#).is_empty());
        assert!(parse_contacts(&"x".repeat(MAX_CONTACTS_BYTES + 1)).is_empty());
    }

    #[test]
    fn suggestions_match_the_start_of_a_word_in_the_name_or_address() {
        let list = [
            contact(Some("Ann Example"), "ann@example.org"),
            contact(Some("Bob Smith"), "bob.smith@work.example"),
            contact(None, "carol@example.org"),
        ];
        let emails = |prefix: &str| -> Vec<&str> {
            suggest(&list, prefix, 10)
                .into_iter()
                .map(|c| c.email.as_str())
                .collect()
        };
        assert_eq!(emails("an"), ["ann@example.org"]);
        assert_eq!(emails("SMI"), ["bob.smith@work.example"]);
        assert_eq!(emails("work"), ["bob.smith@work.example"]);
        assert_eq!(
            emails("ample"),
            Vec::<&str>::new(),
            "not the middle of a word"
        );
        assert!(emails("  ").is_empty());
        assert_eq!(suggest(&list, "e", 1).len(), 1);
    }
}
