//! Fork-owned (T-711): Snooze. A snoozed message is moved to the account's
//! "Snoozed" folder on the server, so it leaves the Inbox everywhere, and is
//! remembered here by its Message-ID and the time it comes back. Pure data:
//! the desktop keeps the list in one app setting and moves due messages back
//! to the Inbox, unread. A message the person moved out of Snoozed by hand is
//! simply not found and forgotten.

use serde::{Deserialize, Serialize};

use crate::error::{MailError, Result};

/// Snoozed messages remembered across every account.
pub const MAX_SNOOZED: usize = 300;
/// Bytes of the stored list; the app-setting store refuses values above 64 KiB.
pub const MAX_SNOOZED_BYTES: usize = 60 * 1024;
/// Messages snoozed in one request.
pub const MAX_SNOOZE_BATCH: usize = 50;
/// The furthest ahead a message can be snoozed.
pub const MAX_SNOOZE_AHEAD_SECS: i64 = 366 * 24 * 60 * 60;
/// The folder snoozed messages wait in, created at the top level when missing.
pub const SNOOZED_FOLDER: &str = "Snoozed";
/// Failed tries before a message is left in Snoozed for the person.
pub const MAX_RETURN_ATTEMPTS: u32 = 10;

/// One snoozed message.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Snoozed {
    /// The account it belongs to.
    pub account: String,
    /// Its Message-ID without angle brackets.
    pub message_id: String,
    /// The folder it waits in.
    pub folder: String,
    /// When it comes back, Unix seconds.
    pub until: i64,
    /// Failed tries to bring it back.
    #[serde(default)]
    pub attempts: u32,
}

/// A Message-ID that can be searched for safely: printable ASCII without
/// spaces, quotes, backslashes or angle brackets, with an `@`.
#[must_use]
pub fn message_id_ok(id: &str) -> bool {
    (3..=250).contains(&id.len())
        && id.contains('@')
        && id
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\' | b'<' | b'>'))
}

/// The Message-ID as headers give it (`<id>` or `id`), or `None` when it
/// cannot be searched for.
#[must_use]
pub fn clean_message_id(raw: &str) -> Option<String> {
    let id = raw.trim().trim_start_matches('<').trim_end_matches('>');
    message_id_ok(id).then(|| id.to_owned())
}

fn entry_ok(entry: &Snoozed) -> bool {
    crate::model::id_ok(&entry.account)
        && message_id_ok(&entry.message_id)
        && !entry.folder.is_empty()
        && entry.folder.len() <= 1024
        && !entry.folder.chars().any(char::is_control)
        && entry.until > 0
}

/// Reads the stored list; anything unreadable, oversized or invalid is an
/// empty list, never half a list.
pub fn parse_snoozed(json: &str) -> Vec<Snoozed> {
    if json.len() > MAX_SNOOZED_BYTES {
        return Vec::new();
    }
    match serde_json::from_str::<Vec<Snoozed>>(json) {
        Ok(list) if list.len() <= MAX_SNOOZED && list.iter().all(entry_ok) => list,
        _ => Vec::new(),
    }
}

/// Writes the list, refusing an invalid entry or one over the bounds.
pub fn serialize_snoozed(list: &[Snoozed]) -> Result<String> {
    if list.len() > MAX_SNOOZED {
        return Err(MailError::TooLarge);
    }
    if !list.iter().all(entry_ok) {
        return Err(MailError::InvalidInput);
    }
    let json = serde_json::to_string(list).map_err(|_| MailError::Internal)?;
    if json.len() > MAX_SNOOZED_BYTES {
        return Err(MailError::TooLarge);
    }
    Ok(json)
}

/// Adds snoozed messages; one already snoozed in the same account gets the
/// new time instead of a second entry.
pub fn add(list: &mut Vec<Snoozed>, added: Vec<Snoozed>) {
    for entry in added {
        if let Some(known) = list
            .iter_mut()
            .find(|known| known.account == entry.account && known.message_id == entry.message_id)
        {
            *known = entry;
        } else {
            list.push(entry);
        }
    }
}

/// The entries due at `now`, per account and folder, soonest first.
#[must_use]
pub fn due(list: &[Snoozed], now: i64) -> Vec<Snoozed> {
    let mut out: Vec<Snoozed> = list
        .iter()
        .filter(|entry| entry.until <= now && entry.attempts < MAX_RETURN_ATTEMPTS)
        .cloned()
        .collect();
    out.sort_by(|a, b| {
        a.until
            .cmp(&b.until)
            .then_with(|| a.message_id.cmp(&b.message_id))
    });
    out
}

/// How long a failed return waits: 1, 2, 4 … at most 64 minutes.
#[must_use]
pub fn retry_after(attempts: u32) -> i64 {
    60 * (1_i64 << attempts.min(6))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, until: i64) -> Snoozed {
        Snoozed {
            account: "a1".into(),
            message_id: format!("{id}@example.com"),
            folder: SNOOZED_FOLDER.into(),
            until,
            attempts: 0,
        }
    }

    #[test]
    fn message_ids_are_cleaned_and_unsafe_ones_refused() {
        assert_eq!(
            clean_message_id(" <CAB=x+y/1$z@mail.example.com> ").as_deref(),
            Some("CAB=x+y/1$z@mail.example.com")
        );
        for bad in ["", "no-at", "a b@x", "a\"b@x", "a\\b@x", "a\r\n@x", "é@x"] {
            assert_eq!(clean_message_id(bad), None, "{bad:?}");
        }
        assert_eq!(clean_message_id(&format!("{}@x", "a".repeat(260))), None);
    }

    #[test]
    fn snoozing_again_moves_the_time_and_due_entries_come_soonest_first() {
        let mut list = vec![entry("one", 300)];
        add(&mut list, vec![entry("two", 100), entry("one", 50)]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].until, 50);
        let ids: Vec<String> = due(&list, 200).into_iter().map(|e| e.message_id).collect();
        assert_eq!(ids, vec!["one@example.com", "two@example.com"]);
        assert!(due(&list, 10).is_empty());
        list[0].attempts = MAX_RETURN_ATTEMPTS;
        assert_eq!(due(&list, 200).len(), 1);
    }

    #[test]
    fn the_stored_list_round_trips_and_bad_lists_read_as_empty() {
        let list = vec![entry("one", 100), entry("two", 200)];
        let json = serialize_snoozed(&list).unwrap();
        assert_eq!(parse_snoozed(&json), list);
        assert!(parse_snoozed("nope").is_empty());
        let mut bad = list.clone();
        bad[1].message_id = "no at".into();
        assert_eq!(serialize_snoozed(&bad), Err(MailError::InvalidInput));
        let bad_json = json.replace("two@example.com", "two example");
        assert!(parse_snoozed(&bad_json).is_empty());
        let many: Vec<Snoozed> = (0..=MAX_SNOOZED)
            .map(|n| entry(&format!("m{n}"), 1))
            .collect();
        assert_eq!(serialize_snoozed(&many), Err(MailError::TooLarge));
    }

    #[test]
    fn failed_returns_wait_longer() {
        assert_eq!(
            (0..8).map(retry_after).collect::<Vec<_>>(),
            vec![60, 120, 240, 480, 960, 1920, 3840, 3840]
        );
    }
}
