//! Resume journal: the small JSON record that lets a boosted download
//! continue after a pause, a dropped connection or a restart.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::plan::{PartRange, MAX_PARTS};

/// Largest journal accepted or written.
pub const MAX_JOURNAL_BYTES: usize = 16 * 1024;
/// Current journal format.
pub const JOURNAL_VERSION: u8 = 1;

const MAX_URL_BYTES: usize = 8192;
const MAX_VALIDATOR_BYTES: usize = 256;

/// What the server said identifies the file, used with `If-Range`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Validator {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

impl Validator {
    /// The `If-Range` value: a strong ETag, else Last-Modified.
    pub fn if_range(&self) -> Option<&str> {
        match self.etag.as_deref() {
            Some(tag) if !tag.starts_with("W/") => Some(tag),
            _ => self.last_modified.as_deref(),
        }
    }

    fn valid(&self) -> bool {
        let ok = |v: &Option<String>| {
            v.as_deref().is_none_or(|s| {
                !s.is_empty()
                    && s.len() <= MAX_VALIDATOR_BYTES
                    && s.bytes().all(|b| (0x20..=0x7e).contains(&b))
            })
        };
        (self.etag.is_some() || self.last_modified.is_some())
            && ok(&self.etag)
            && ok(&self.last_modified)
    }
}

/// Everything needed to continue a download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    pub v: u8,
    pub url: String,
    pub validator: Validator,
    pub total: u64,
    pub parts: Vec<PartRange>,
    pub user_paused: bool,
    pub scheduled_at: Option<i64>,
}

impl Journal {
    /// Bytes already written, across all parts.
    pub fn received(&self) -> u64 {
        self.parts
            .iter()
            .map(|p| p.next.saturating_sub(p.start).min(p.end - p.start + 1))
            .sum()
    }

    /// True when every part has reached its end.
    pub fn complete(&self) -> bool {
        self.parts.iter().all(|p| p.next > p.end)
    }

    /// Structural checks; never trust a journal read from disk.
    pub fn validate(&self) -> bool {
        if self.v != JOURNAL_VERSION || self.total < 1 {
            return false;
        }
        if self.url.len() > MAX_URL_BYTES {
            return false;
        }
        let Ok(url) = Url::parse(&self.url) else {
            return false;
        };
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return false;
        }
        if !self.validator.valid() {
            return false;
        }
        if self.scheduled_at.is_some_and(|t| t < 0) {
            return false;
        }
        if self.parts.is_empty() || self.parts.len() > MAX_PARTS {
            return false;
        }
        let mut expected_start = 0u64;
        for p in &self.parts {
            if p.start != expected_start || p.end < p.start || p.end >= self.total {
                return false;
            }
            if p.next < p.start || p.next > p.end + 1 {
                return false;
            }
            expected_start = p.end + 1;
        }
        expected_start == self.total
    }

    /// Serialise a valid journal within the size bound.
    pub fn to_json(&self) -> Option<String> {
        if !self.validate() {
            return None;
        }
        let json = serde_json::to_string(self).ok()?;
        (json.len() <= MAX_JOURNAL_BYTES).then_some(json)
    }

    /// Parse a journal: length bound first, then parse, then validate.
    pub fn from_json(json: &str) -> Option<Journal> {
        if json.len() > MAX_JOURNAL_BYTES {
            return None;
        }
        let journal: Journal = serde_json::from_str(json).ok()?;
        journal.validate().then_some(journal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::plan_parts;

    fn sample() -> Journal {
        let total = 10 * 1024 * 1024;
        Journal {
            v: JOURNAL_VERSION,
            url: "https://example.com/file.bin".into(),
            validator: Validator {
                etag: Some("\"abc\"".into()),
                last_modified: Some("Wed, 21 Oct 2015 07:28:00 GMT".into()),
            },
            total,
            parts: plan_parts(total, 4),
            user_paused: false,
            scheduled_at: Some(1_700_000_000),
        }
    }

    #[test]
    fn booster_journal_round_trip() {
        let mut j = sample();
        j.parts[0].next += 1000;
        let json = j.to_json().expect("valid");
        assert_eq!(Journal::from_json(&json), Some(j.clone()));
        assert_eq!(j.received(), 1000);
        assert!(!j.complete());
    }

    #[test]
    fn booster_journal_complete_and_received() {
        let mut j = sample();
        for p in &mut j.parts {
            p.next = p.end + 1;
        }
        assert!(j.complete());
        assert_eq!(j.received(), j.total);
    }

    #[test]
    fn booster_journal_refuses_wrong_version() {
        let mut j = sample();
        j.v = 2;
        assert!(!j.validate());
        assert!(j.to_json().is_none());
    }

    #[test]
    fn booster_journal_refuses_bad_urls() {
        for url in [
            "ftp://example.com/file.bin",
            "https://user:pw@example.com/file.bin",
            "https://user@example.com/file.bin",
            "not a url",
            "file:///etc/passwd",
        ] {
            let mut j = sample();
            j.url = url.into();
            assert!(!j.validate(), "{url}");
        }
        let mut j = sample();
        j.url = format!("https://example.com/{}", "a".repeat(MAX_URL_BYTES));
        assert!(!j.validate());
    }

    #[test]
    fn booster_journal_refuses_overlapping_parts() {
        let mut j = sample();
        j.parts[1].start -= 1;
        assert!(!j.validate());
    }

    #[test]
    fn booster_journal_refuses_gap_between_parts() {
        let mut j = sample();
        j.parts[1].start += 1;
        j.parts[1].next = j.parts[1].start;
        assert!(!j.validate());
        let mut j = sample();
        j.parts[0].end -= 1;
        assert!(!j.validate());
    }

    #[test]
    fn booster_journal_refuses_next_beyond_end() {
        let mut j = sample();
        j.parts[0].next = j.parts[0].end + 2;
        assert!(!j.validate());
        let mut j = sample();
        j.parts[1].next = j.parts[1].start - 1;
        assert!(!j.validate());
    }

    #[test]
    fn booster_journal_refuses_bad_shape() {
        let mut j = sample();
        j.parts.clear();
        assert!(!j.validate());
        let mut j = sample();
        j.total = 0;
        assert!(!j.validate());
        let mut j = sample();
        j.scheduled_at = Some(-1);
        assert!(!j.validate());
        let mut j = sample();
        j.total += 1;
        assert!(!j.validate());
        let mut j = sample();
        j.parts = plan_parts(j.total, 8);
        j.parts.push(PartRange {
            start: j.total,
            end: j.total,
            next: j.total,
        });
        assert!(!j.validate());
    }

    #[test]
    fn booster_journal_refuses_bad_validator() {
        let mut j = sample();
        j.validator = Validator::default();
        assert!(!j.validate());
        let mut j = sample();
        j.validator.etag = Some("x".repeat(257));
        assert!(!j.validate());
        let mut j = sample();
        j.validator.etag = Some("tag\r\nInjected: 1".into());
        assert!(!j.validate());
    }

    #[test]
    fn booster_journal_refuses_oversized_json() {
        let mut json = sample().to_json().unwrap();
        json.push_str(&" ".repeat(MAX_JOURNAL_BYTES));
        assert!(Journal::from_json(&json).is_none());
    }

    #[test]
    fn booster_journal_refuses_unknown_field() {
        let json = sample().to_json().unwrap();
        let tampered = json.replacen('{', "{\"extra\":1,", 1);
        assert!(Journal::from_json(&tampered).is_none());
        let nested = json.replacen("\"etag\"", "\"extra\":1,\"etag\"", 1);
        assert!(Journal::from_json(&nested).is_none());
        assert!(Journal::from_json("not json").is_none());
    }

    #[test]
    fn booster_journal_if_range_prefers_strong_etag() {
        let mut v = Validator {
            etag: Some("\"abc\"".into()),
            last_modified: Some("lm".into()),
        };
        assert_eq!(v.if_range(), Some("\"abc\""));
        v.etag = Some("W/\"abc\"".into());
        assert_eq!(v.if_range(), Some("lm"));
        v.last_modified = None;
        assert_eq!(v.if_range(), None);
    }
}
