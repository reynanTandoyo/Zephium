//! Context meter rules for an Ask Zephium chat: how many tokens a chat uses,
//! the limit that makes compaction due, and the shape of a compaction
//! checkpoint. Pure: no I/O, no clock, no store. The meter, automatic
//! compaction and the prompt builder all read these numbers, so they cannot
//! drift apart.

use crate::text;

/// Default compaction threshold in estimated tokens (the setting's default).
pub const DEFAULT_LIMIT: u32 = 500_000;
/// Smallest threshold a configured value is clamped to.
pub const MIN_LIMIT: u32 = 50_000;
/// Largest threshold a configured value is clamped to.
pub const MAX_LIMIT: u32 = 2_000_000;
/// The threshold never exceeds this share of the model's window, in percent.
pub const WINDOW_SHARE_PERCENT: u32 = 85;
/// The window assumed for a model whose window is not known: the smallest a
/// listed chat model is given when its provider names none (T-797). A chat is
/// compacted early rather than overflowing a model it knows nothing about.
pub const UNKNOWN_WINDOW: u32 = 128_000;
/// Largest checkpoint summary kept, in bytes.
pub const MAX_SUMMARY_BYTES: usize = 16 * 1024;
/// The effective limit never goes below this, even for a tiny window.
const FLOOR: u32 = 1_000;

/// Estimated tokens of `text`: one token per four characters, rounded up.
/// Counts characters rather than bytes and saturates at `u32::MAX`.
pub fn estimate_tokens(text: &str) -> u32 {
    let tokens = text.chars().count().div_ceil(4);
    u32::try_from(tokens).unwrap_or(u32::MAX)
}

/// The window the compaction limit is measured against: `model_window`, or
/// [`UNKNOWN_WINDOW`] when it is zero (unknown).
pub fn window_or_default(model_window: u32) -> u32 {
    if model_window > 0 {
        model_window
    } else {
        UNKNOWN_WINDOW
    }
}

/// The compaction limit: `configured` clamped to `MIN_LIMIT..=MAX_LIMIT`, then
/// at most 85 percent of the model's window. Zero means the window is unknown,
/// and then [`UNKNOWN_WINDOW`] is assumed rather than the raw setting, so the
/// point never sits above a window nobody checked (T-797). Never below 1,000
/// tokens.
pub fn effective_limit(configured: u32, model_window: u32) -> u32 {
    let configured = configured.clamp(MIN_LIMIT, MAX_LIMIT);
    let window = window_or_default(model_window);
    let share = u64::from(window) * u64::from(WINDOW_SHARE_PERCENT) / 100;
    configured
        .min(u32::try_from(share).unwrap_or(u32::MAX))
        .max(FLOOR)
}

/// Tokens a chat uses now, and the limit it is measured against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meter {
    /// Tokens used: the latest call's input tokens, or the estimate.
    pub used: u32,
    /// The compaction limit (see [`effective_limit`]).
    pub limit: u32,
    /// True when `used` is an estimate rather than a count the model reported.
    pub estimate: bool,
}

impl Meter {
    /// The share of the limit in use, from 0 to 100. Saturates at 100 and is 0
    /// when the limit is 0.
    pub fn percent(&self) -> u8 {
        if self.limit == 0 {
            return 0;
        }
        let percent = u64::from(self.used) * 100 / u64::from(self.limit);
        u8::try_from(percent.min(100)).unwrap_or(100)
    }

    /// True when compaction is due: the limit is set and `used` has reached it.
    pub fn due(&self) -> bool {
        self.limit > 0 && self.used >= self.limit
    }
}

/// The meter for a chat. When the model reported the input tokens of its last
/// call, those are used; otherwise `pending_estimate` is used and marked as an
/// estimate.
pub fn meter(last_input_tokens: Option<u32>, pending_estimate: u32, limit: u32) -> Meter {
    match last_input_tokens {
        Some(used) => Meter {
            used,
            limit,
            estimate: false,
        },
        None => Meter {
            used: pending_estimate,
            limit,
            estimate: true,
        },
    }
}

/// A compaction checkpoint: `summary` stands in for the first `up_to` messages
/// of the chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    /// Number of messages, counted from the start of the chat, that the summary
    /// replaces.
    pub up_to: u32,
    /// The summary, already cleaned and bounded by [`clean_summary`].
    pub summary: String,
}

/// Cleans a model's summary. Control and invisible characters are removed
/// line by line, line breaks are kept, and the text is cut at
/// [`MAX_SUMMARY_BYTES`] on a character boundary. `None` when nothing is left.
pub fn clean_summary(raw: &str) -> Option<String> {
    let lines: Vec<String> = raw.split('\n').map(text::clean).collect();
    let cleaned = lines.join("\n");
    let cleaned = cleaned.trim_matches('\n');
    if cleaned.trim().is_empty() {
        return None;
    }
    let mut end = cleaned.len().min(MAX_SUMMARY_BYTES);
    while !cleaned.is_char_boundary(end) {
        end -= 1;
    }
    Some(cleaned[..end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_counts_characters_in_quarters_rounded_up() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        // Twelve emoji are twelve characters (48 bytes): three tokens.
        assert_eq!(estimate_tokens(&"😀".repeat(12)), 3);
    }

    #[test]
    fn effective_limit_clamps_and_respects_the_window() {
        assert_eq!(effective_limit(500_000, 200_000), 170_000);
        assert_eq!(effective_limit(500_000, 1_000_000), 500_000);
        assert_eq!(effective_limit(10, 0), MIN_LIMIT);
        assert_eq!(effective_limit(10, 200_000), MIN_LIMIT);
        assert_eq!(effective_limit(3_000_000, 10_000_000), MAX_LIMIT);
        assert_eq!(effective_limit(500_000, 1_000), 1_000);
        assert_eq!(effective_limit(500_000, u32::MAX), 500_000);
    }

    #[test]
    fn a_setting_above_the_window_share_is_clamped_below_the_window() {
        // T-797: Claude Code Sonnet holds 200K, so 500K compacts at 170K.
        for setting in [250_000, 500_000, 1_000_000, MAX_LIMIT] {
            let limit = effective_limit(setting, 200_000);
            assert_eq!(limit, 170_000, "{setting}");
            assert!(limit < 200_000);
        }
        // A setting already below the share is kept.
        assert_eq!(effective_limit(100_000, 200_000), 100_000);
    }

    #[test]
    fn an_unknown_window_assumes_the_conservative_default_not_the_setting() {
        assert_eq!(window_or_default(0), UNKNOWN_WINDOW);
        assert_eq!(window_or_default(200_000), 200_000);
        assert_eq!(effective_limit(500_000, 0), 108_800);
        assert_eq!(effective_limit(3_000_000, 0), 108_800);
        assert_eq!(
            effective_limit(500_000, 0),
            effective_limit(500_000, UNKNOWN_WINDOW)
        );
        assert!(effective_limit(DEFAULT_LIMIT, 0) < DEFAULT_LIMIT);
    }

    #[test]
    fn percent_and_due_cover_the_edges() {
        let at = |used, limit| Meter {
            used,
            limit,
            estimate: false,
        };
        assert_eq!(at(0, 100).percent(), 0);
        assert_eq!(at(99, 100).percent(), 99);
        assert_eq!(at(100, 100).percent(), 100);
        assert_eq!(at(250, 100).percent(), 100);
        assert_eq!(at(5, 0).percent(), 0);
        assert!(!at(99, 100).due());
        assert!(at(100, 100).due());
        assert!(at(101, 100).due());
        assert!(!at(1_000_000, 0).due());
    }

    #[test]
    fn meter_prefers_the_number_the_model_reported() {
        assert_eq!(
            meter(Some(1_234), 99, 500_000),
            Meter {
                used: 1_234,
                limit: 500_000,
                estimate: false,
            }
        );
        assert_eq!(
            meter(None, 99, 500_000),
            Meter {
                used: 99,
                limit: 500_000,
                estimate: true,
            }
        );
    }

    #[test]
    fn clean_summary_strips_controls_keeps_newlines_and_bounds_bytes() {
        assert_eq!(
            clean_summary("first\u{0007} line\nsecond\u{200B}line"),
            Some("first line\nsecondline".to_owned())
        );
        assert_eq!(clean_summary(" \n\t \n"), None);
        assert_eq!(clean_summary(""), None);

        // 3-byte characters: the cut must fall on a boundary, not inside one.
        let long = "€".repeat(7_000);
        let cut = clean_summary(&long).unwrap();
        assert!(cut.len() <= MAX_SUMMARY_BYTES);
        assert_eq!(cut.len(), 16_383);
        assert!(cut.chars().all(|c| c == '€'));

        let twenty_kib = "é".repeat(10_240);
        assert_eq!(clean_summary(&twenty_kib).unwrap().len(), MAX_SUMMARY_BYTES);
    }
}
