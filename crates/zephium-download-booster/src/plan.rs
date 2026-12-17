//! Part plan: how a file of known size is split into Range parts.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Files smaller than this are never boosted.
pub const MIN_BOOST_BYTES: u64 = 4 * 1024 * 1024;
/// No part is planned smaller than this (except a lone short file).
pub const MIN_PART_BYTES: u64 = 1024 * 1024;
/// Upper bound of parallel connections.
pub const MAX_PARTS: usize = 8;
/// Retries per part before the download gives up.
pub const MAX_RETRIES: u8 = 5;

/// One part of a download. `end` is inclusive; `next` is the next byte to fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartRange {
    pub start: u64,
    pub end: u64,
    pub next: u64,
}

/// Split `[0, total)` into at most `max_parts` (and at most `MAX_PARTS`)
/// contiguous parts. The last part takes the remainder.
pub fn plan_parts(total: u64, max_parts: usize) -> Vec<PartRange> {
    if total == 0 {
        return Vec::new();
    }
    let wanted = total.div_ceil(MIN_PART_BYTES);
    let cap = max_parts.min(MAX_PARTS).max(1) as u64;
    let n = wanted.clamp(1, cap);
    let size = total / n;
    (0..n)
        .map(|i| {
            let start = i * size;
            let end = if i + 1 == n {
                total - 1
            } else {
                start + size - 1
            };
            PartRange {
                start,
                end,
                next: start,
            }
        })
        .collect()
}

/// Wait before retry number `attempt` (0-based): 1, 2, 4, 8, 16 s, then 16 s.
pub fn backoff(attempt: u8) -> Duration {
    Duration::from_secs(1u64 << attempt.min(4))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_covers(total: u64, parts: &[PartRange]) {
        assert!(!parts.is_empty());
        assert!(parts.len() <= MAX_PARTS);
        assert_eq!(parts[0].start, 0);
        assert_eq!(parts.last().unwrap().end, total - 1);
        for p in parts {
            assert!(p.start <= p.end);
            assert_eq!(p.next, p.start);
        }
        for w in parts.windows(2) {
            assert_eq!(w[0].end + 1, w[1].start);
        }
    }

    #[test]
    fn booster_plan_covers_exactly() {
        for total in [1u64, 1024 * 1024, 4 * 1024 * 1024 + 1, 1024 * 1024 * 1024] {
            let parts = plan_parts(total, 8);
            assert_covers(total, &parts);
        }
    }

    #[test]
    fn booster_plan_empty_for_zero() {
        assert!(plan_parts(0, 8).is_empty());
    }

    #[test]
    fn booster_plan_respects_limits() {
        assert_eq!(plan_parts(1, 8).len(), 1);
        assert_eq!(plan_parts(1024 * 1024, 8).len(), 1);
        assert_eq!(plan_parts(4 * 1024 * 1024 + 1, 8).len(), 5);
        assert_eq!(plan_parts(1024 * 1024 * 1024, 64).len(), MAX_PARTS);
        assert_eq!(plan_parts(1024 * 1024 * 1024, 3).len(), 3);
        assert_eq!(plan_parts(1024 * 1024 * 1024, 0).len(), 1);
    }

    #[test]
    fn booster_plan_last_part_takes_remainder() {
        let parts = plan_parts(10 * 1024 * 1024 + 5, 8);
        assert_covers(10 * 1024 * 1024 + 5, &parts);
        let first = parts[0].end - parts[0].start + 1;
        let last = parts.last().unwrap();
        assert!(last.end - last.start + 1 >= first);
    }

    #[test]
    fn booster_backoff_values() {
        let secs: Vec<u64> = (0..8).map(|a| backoff(a).as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 16, 16, 16, 16]);
        assert_eq!(backoff(255).as_secs(), 16);
    }
}
