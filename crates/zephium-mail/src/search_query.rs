//! Fork-owned (T-700): the operators a Mail search understands.
//!
//! `from:`, `to:`, `subject:`, `body:` (T-746), `has:attachment`,
//! `before:YYYY-MM-DD` and `after:YYYY-MM-DD`; every other word is free text. A value may be quoted
//! (`from:"Ann Example"`). The query is parsed once into a bounded
//! [`SearchQuery`] that both the server search (IMAP `UID SEARCH`) and the
//! local index use, so the two never disagree about what a word means. An
//! unknown `key:value` stays free text, so a search for `re:` still works.

use crate::error::{MailError, Result};
use crate::limits::MAX_QUERY_BYTES;

/// Words (free or with an operator) one query keeps.
pub const MAX_SEARCH_WORDS: usize = 8;
/// Characters of one word kept.
pub const MAX_SEARCH_WORD_CHARS: usize = 64;

/// A calendar day, as written in `before:` and `after:`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Day {
    /// The year, 1970 to 9999.
    pub year: i32,
    /// The month, 1 to 12.
    pub month: u8,
    /// The day of the month.
    pub day: u8,
}

impl Day {
    /// Parses `YYYY-MM-DD` (also `YYYY/MM/DD`) for a real date between 1970 and 9999.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split(['-', '/']);
        let year: i32 = parts.next()?.parse().ok()?;
        let month: u8 = parts.next()?.parse().ok()?;
        let day: u8 = parts.next()?.parse().ok()?;
        if parts.next().is_some() || !(1970..=9999).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let days = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        (1..=days)
            .contains(&day)
            .then_some(Self { year, month, day })
    }

    /// The day as IMAP writes it: `1-Jan-2024`.
    pub fn imap(self) -> String {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        format!(
            "{}-{}-{}",
            self.day,
            MONTHS[usize::from(self.month - 1)],
            self.year
        )
    }

    /// Seconds since 1970 at the start of the day, in UTC.
    pub fn unix_start(self) -> i64 {
        // Days from civil (Howard Hinnant's algorithm).
        let (y, m, d) = (
            i64::from(self.year),
            i64::from(self.month),
            i64::from(self.day),
        );
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        (era * 146_097 + doe - 719_468) * 86_400
    }
}

/// A parsed search. Every list is bounded by [`MAX_SEARCH_WORDS`] together.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SearchQuery {
    /// Free words, matched against subject, sender and text.
    pub text: Vec<String>,
    /// `from:` values.
    pub from: Vec<String>,
    /// `to:` values (To and Cc).
    pub to: Vec<String>,
    /// `subject:` values.
    pub subject: Vec<String>,
    /// `body:` values: words in the message text only (T-746).
    pub body: Vec<String>,
    /// `has:attachment`.
    pub has_attachment: bool,
    /// `before:` — strictly before the start of that day.
    pub before: Option<Day>,
    /// `after:` — on or after that day.
    pub after: Option<Day>,
}

impl SearchQuery {
    /// True when the query asks for nothing.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
            && self.from.is_empty()
            && self.to.is_empty()
            && self.subject.is_empty()
            && self.body.is_empty()
            && !self.has_attachment
            && self.before.is_none()
            && self.after.is_none()
    }

    fn words(&self) -> usize {
        self.text.len() + self.from.len() + self.to.len() + self.subject.len() + self.body.len()
    }
}

/// Splits a query into words; a double-quoted run is one word.
fn split(query: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in query.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn clean(word: &str) -> Option<String> {
    let kept: String = word.trim().chars().take(MAX_SEARCH_WORD_CHARS).collect();
    (!kept.is_empty()).then_some(kept)
}

/// Parses a search. Empty, over-long or control-character queries are
/// `InvalidInput`; extra words past the bound are dropped.
pub fn parse(query: &str) -> Result<SearchQuery> {
    let trimmed = query.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_QUERY_BYTES
        || trimmed.chars().any(char::is_control)
    {
        return Err(MailError::InvalidInput);
    }
    let mut parsed = SearchQuery::default();
    for word in split(trimmed) {
        if parsed.words() >= MAX_SEARCH_WORDS {
            break;
        }
        let (key, value) = match word.split_once(':') {
            Some((key, value)) if !value.is_empty() => (key.to_ascii_lowercase(), value),
            _ => (String::new(), word.as_str()),
        };
        match key.as_str() {
            "from" => parsed.from.extend(clean(value)),
            "to" => parsed.to.extend(clean(value)),
            "subject" => parsed.subject.extend(clean(value)),
            "body" => parsed.body.extend(clean(value)),
            "has"
                if matches!(
                    value.to_ascii_lowercase().as_str(),
                    "attachment" | "attachments"
                ) =>
            {
                parsed.has_attachment = true;
            }
            "before" if Day::parse(value).is_some() => parsed.before = Day::parse(value),
            "after" if Day::parse(value).is_some() => parsed.after = Day::parse(value),
            _ => parsed.text.extend(clean(&word)),
        }
    }
    if parsed.is_empty() {
        return Err(MailError::InvalidInput);
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operators_are_read_and_the_rest_is_free_text() {
        let parsed = parse(
            r#"invoice from:ann to:"Bob Smith" subject:Q3 has:attachment before:2024-03-01 after:2024/01/15"#,
        )
        .unwrap();
        assert_eq!(parsed.text, ["invoice"]);
        assert_eq!(parsed.from, ["ann"]);
        assert_eq!(parsed.to, ["Bob Smith"]);
        assert_eq!(parsed.subject, ["Q3"]);
        assert!(parsed.has_attachment);
        assert_eq!(parsed.before.unwrap().imap(), "1-Mar-2024");
        assert_eq!(parsed.after.unwrap().imap(), "15-Jan-2024");
    }

    #[test]
    fn body_words_are_their_own_operator() {
        let parsed = parse(r#"body:"quarterly plan" from:ann"#).unwrap();
        assert_eq!(parsed.body, ["quarterly plan"]);
        assert!(parsed.text.is_empty());
        assert_eq!(parse("body:").unwrap().text, ["body:"]);
    }

    #[test]
    fn unknown_or_malformed_operators_stay_text() {
        let parsed = parse("re:hello before:yesterday has:pictures FROM:Ann").unwrap();
        assert_eq!(
            parsed.text,
            ["re:hello", "before:yesterday", "has:pictures"]
        );
        assert_eq!(parsed.from, ["Ann"], "operator names ignore case");
        assert_eq!(parse("from:").unwrap().text, ["from:"]);
    }

    #[test]
    fn empty_long_or_control_queries_are_refused_and_words_are_bounded() {
        for bad in ["", "   ", "x\r\nA1 DELETE", "x\0", "\"\""] {
            assert_eq!(parse(bad), Err(MailError::InvalidInput), "{bad:?}");
        }
        assert_eq!(
            parse(&"a".repeat(MAX_QUERY_BYTES + 1)),
            Err(MailError::InvalidInput)
        );
        let many = (0..20)
            .map(|n| format!("w{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(parse(&many).unwrap().text.len(), MAX_SEARCH_WORDS);
        let long = parse(&"x".repeat(200)).unwrap();
        assert_eq!(long.text[0].chars().count(), MAX_SEARCH_WORD_CHARS);
    }

    #[test]
    fn only_real_days_parse_and_their_start_is_utc_midnight() {
        assert_eq!(
            Day::parse("2024-02-29").map(Day::unix_start),
            Some(1_709_164_800)
        );
        assert_eq!(Day::parse("1970-01-01").map(Day::unix_start), Some(0));
        for bad in [
            "2023-02-29",
            "2024-13-01",
            "2024-04-31",
            "1969-12-31",
            "2024-1",
            "x-y-z",
        ] {
            assert_eq!(Day::parse(bad), None, "{bad}");
        }
    }
}
