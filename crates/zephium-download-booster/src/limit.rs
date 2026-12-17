//! Speed limiter: a token bucket with time passed in, so it stays pure.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[derive(Debug)]
struct Bucket {
    /// Bytes per second, `None` when unlimited.
    rate: Option<u64>,
    /// Available budget in bytes; negative while the caller is in debt.
    tokens: f64,
    last: Option<Instant>,
}

/// Shared limit for all parts of one download or all downloads.
#[derive(Clone, Debug)]
pub struct RateLimit(Arc<Mutex<Bucket>>);

impl RateLimit {
    pub fn new(kib_per_second: Option<u32>) -> Self {
        let rate = rate_of(kib_per_second);
        Self(Arc::new(Mutex::new(Bucket {
            rate,
            tokens: rate.unwrap_or(0) as f64,
            last: None,
        })))
    }

    /// Change the limit; `None` or 0 means unlimited.
    pub fn set(&self, kib_per_second: Option<u32>) {
        let rate = rate_of(kib_per_second);
        let mut b = self.lock();
        b.rate = rate;
        b.tokens = match rate {
            Some(r) => b.tokens.min(r as f64),
            None => 0.0,
        };
    }

    /// How long the caller must wait before writing `bytes`.
    pub fn take(&self, bytes: u64, now: Instant) -> Duration {
        let mut b = self.lock();
        let Some(rate) = b.rate else {
            b.last = Some(now);
            return Duration::ZERO;
        };
        let capacity = rate as f64;
        if let Some(last) = b.last {
            let elapsed = now.saturating_duration_since(last).as_secs_f64();
            b.tokens = (b.tokens + elapsed * capacity).min(capacity);
        } else {
            b.tokens = capacity;
        }
        b.last = Some(now);
        b.tokens -= bytes as f64;
        if b.tokens >= 0.0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(-b.tokens / capacity)
        }
    }

    fn lock(&self) -> MutexGuard<'_, Bucket> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn rate_of(kib_per_second: Option<u32>) -> Option<u64> {
    kib_per_second
        .filter(|k| *k > 0)
        .map(|k| u64::from(k) * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn booster_limit_unlimited_never_waits() {
        let limit = RateLimit::new(None);
        let now = Instant::now();
        assert_eq!(limit.take(u64::MAX / 2, now), Duration::ZERO);
        assert_eq!(limit.take(1 << 40, now), Duration::ZERO);
        let zero = RateLimit::new(Some(0));
        assert_eq!(zero.take(1 << 40, now), Duration::ZERO);
    }

    #[test]
    fn booster_limit_waits_after_first_second_budget() {
        let limit = RateLimit::new(Some(1024));
        let now = Instant::now();
        // 2 MiB at 1024 KiB/s: the first second's budget is free, 1 MiB is debt.
        let wait = limit.take(2 * 1024 * 1024, now);
        assert!((wait.as_secs_f64() - 1.0).abs() < 0.01, "waited {wait:?}");
    }

    #[test]
    fn booster_limit_refills_with_time() {
        let limit = RateLimit::new(Some(1024));
        let now = Instant::now();
        let _ = limit.take(2 * 1024 * 1024, now);
        // After two seconds the debt is repaid and the bucket is full again.
        let later = now + Duration::from_secs(2);
        assert_eq!(limit.take(1024 * 1024, later), Duration::ZERO);
    }

    #[test]
    fn booster_limit_set_changes_rate() {
        let limit = RateLimit::new(Some(1024));
        let now = Instant::now();
        limit.set(None);
        assert_eq!(limit.take(10 * 1024 * 1024, now), Duration::ZERO);
        limit.set(Some(512));
        let wait = limit.take(1024 * 1024, now);
        assert!(wait > Duration::ZERO);
    }

    #[test]
    fn booster_limit_recovers_from_poisoned_lock() {
        let limit = RateLimit::new(Some(1024));
        let clone = limit.clone();
        let _ = std::thread::spawn(move || {
            let _guard = clone.0.lock().unwrap();
            panic!("poison");
        })
        .join();
        assert_eq!(limit.take(1, Instant::now()), Duration::ZERO);
    }
}
