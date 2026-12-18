//! Limits of the server for outside AI apps (T-989): message size, session and
//! app counts, call rate, calls in flight and the call deadline.

use std::collections::HashMap;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, ReadBuf};

/// One JSON-RPC message in (one line). A longer line ends the session.
pub const MAX_MESSAGE_BYTES: usize = 256 * 1024;
/// Open sessions of all apps together.
pub const MAX_SESSIONS_TOTAL: usize = 8;
/// Open sessions of one app.
pub const MAX_SESSIONS_PER_APP: usize = 3;
/// Connected apps per profile.
pub const MAX_APPS_PER_PROFILE: usize = 10;
/// Calls of one app running at the same time.
pub const MAX_IN_FLIGHT_PER_APP: usize = 4;
/// Longest time one call may take.
pub const CALL_DEADLINE: Duration = Duration::from_secs(90);
/// Burst size of the call rate limit.
pub const RATE_CAPACITY: u32 = 20;
/// Calls added back per second (120 per minute).
pub const RATE_REFILL_PER_SEC: u32 = 2;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A token is 1000 milli-tokens, so the refill math stays exact integers.
const TOKEN: u64 = 1000;

struct Bucket {
    milli_tokens: u64,
    last: Instant,
}

/// Token bucket per app id: `RATE_CAPACITY` burst, `RATE_REFILL_PER_SEC` back
/// per second.
#[derive(Default)]
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes one token; `false` if the app is over its rate.
    pub fn try_take(&self, app_id: &str, now: Instant) -> bool {
        let capacity = u64::from(RATE_CAPACITY) * TOKEN;
        let mut buckets = lock(&self.buckets);
        let bucket = buckets.entry(app_id.to_owned()).or_insert(Bucket {
            milli_tokens: capacity,
            last: now,
        });
        if now > bucket.last {
            let elapsed = now.duration_since(bucket.last);
            let ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
            // 2 tokens per second = 2 milli-tokens per millisecond.
            let added = ms.saturating_mul(u64::from(RATE_REFILL_PER_SEC));
            bucket.milli_tokens = bucket.milli_tokens.saturating_add(added).min(capacity);
            // Keep the sub-millisecond remainder for the next call.
            bucket.last += Duration::from_millis(ms);
        }
        if bucket.milli_tokens >= TOKEN {
            bucket.milli_tokens -= TOKEN;
            true
        } else {
            false
        }
    }

    /// Drops the bucket of a disconnected app.
    pub fn forget(&self, app_id: &str) {
        lock(&self.buckets).remove(app_id);
    }
}

/// Counts calls in flight per app.
#[derive(Clone, Default)]
pub struct InFlight {
    counts: Arc<Mutex<HashMap<String, usize>>>,
}

impl InFlight {
    pub fn new() -> Self {
        Self::default()
    }

    /// A guard while the call runs, or `None` at `MAX_IN_FLIGHT_PER_APP`.
    pub fn enter(&self, app_id: &str) -> Option<InFlightGuard> {
        let mut counts = lock(&self.counts);
        let n = counts.entry(app_id.to_owned()).or_insert(0);
        if *n >= MAX_IN_FLIGHT_PER_APP {
            return None;
        }
        *n += 1;
        Some(InFlightGuard {
            counts: Arc::clone(&self.counts),
            app_id: app_id.to_owned(),
        })
    }

    /// Calls of this app running now.
    pub fn count(&self, app_id: &str) -> usize {
        lock(&self.counts).get(app_id).copied().unwrap_or(0)
    }
}

/// Frees the in-flight slot when dropped.
pub struct InFlightGuard {
    counts: Arc<Mutex<HashMap<String, usize>>>,
    app_id: String,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        let mut counts = lock(&self.counts);
        if let Some(n) = counts.get_mut(&self.app_id) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                counts.remove(&self.app_id);
            }
        }
    }
}

/// Wraps a reader and fails with `InvalidData` once one line (the bytes since
/// the last `\n`) is longer than `MAX_MESSAGE_BYTES`. Stays failed afterwards.
pub struct CappedLines<R> {
    inner: R,
    line_bytes: usize,
    tripped: bool,
}

impl<R> CappedLines<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            line_bytes: 0,
            tripped: false,
        }
    }

    pub fn into_inner(self) -> R {
        self.inner
    }
}

fn too_long() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "message too long")
}

impl<R: AsyncRead + Unpin> AsyncRead for CappedLines<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.tripped {
            return Poll::Ready(Err(too_long()));
        }
        let before = buf.filled().len();
        match Pin::new(&mut self.inner).poll_read(cx, buf) {
            Poll::Ready(Ok(())) => {
                let mut line_bytes = self.line_bytes;
                for &b in &buf.filled()[before..] {
                    if b == b'\n' {
                        line_bytes = 0;
                    } else {
                        line_bytes += 1;
                        if line_bytes > MAX_MESSAGE_BYTES {
                            self.tripped = true;
                            // An erroring read hands out no bytes.
                            buf.set_filled(before);
                            return Poll::Ready(Err(too_long()));
                        }
                    }
                }
                self.line_bytes = line_bytes;
                Poll::Ready(Ok(()))
            }
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[test]
    fn rate_limiter_refuses_the_21st_immediate_call_and_refills() {
        let limiter = RateLimiter::new();
        let t0 = Instant::now();
        for i in 0..RATE_CAPACITY {
            assert!(limiter.try_take("a", t0), "call {i}");
        }
        assert!(!limiter.try_take("a", t0));
        // Another app has its own bucket.
        assert!(limiter.try_take("b", t0));
        // 400 ms is 0.8 token: still refused.
        assert!(!limiter.try_take("a", t0 + Duration::from_millis(400)));
        // 500 ms in total is one token back.
        assert!(limiter.try_take("a", t0 + Duration::from_millis(500)));
        assert!(!limiter.try_take("a", t0 + Duration::from_millis(500)));
        // A long pause refills only up to the capacity.
        let later = t0 + Duration::from_secs(3600);
        for _ in 0..RATE_CAPACITY {
            assert!(limiter.try_take("a", later));
        }
        assert!(!limiter.try_take("a", later));
    }

    #[test]
    fn rate_limiter_forget_resets_the_app() {
        let limiter = RateLimiter::new();
        let t0 = Instant::now();
        for _ in 0..RATE_CAPACITY {
            assert!(limiter.try_take("a", t0));
        }
        assert!(!limiter.try_take("a", t0));
        limiter.forget("a");
        assert!(limiter.try_take("a", t0));
    }

    #[test]
    fn in_flight_refuses_the_fifth_and_frees_on_drop() {
        let in_flight = InFlight::new();
        let guards: Vec<_> = (0..MAX_IN_FLIGHT_PER_APP)
            .map(|_| in_flight.enter("a").expect("slot"))
            .collect();
        assert!(in_flight.enter("a").is_none());
        // Another app is not affected.
        assert!(in_flight.enter("b").is_some());
        assert_eq!(in_flight.count("a"), MAX_IN_FLIGHT_PER_APP);
        drop(guards);
        assert_eq!(in_flight.count("a"), 0);
        assert!(in_flight.enter("a").is_some());
    }

    #[tokio::test]
    async fn capped_lines_pass_many_short_lines() {
        let mut data = Vec::new();
        for i in 0..1000 {
            data.extend_from_slice(format!("{{\"id\":{i}}}\n").as_bytes());
        }
        let mut reader = CappedLines::new(&data[..]);
        let mut out = Vec::new();
        reader
            .read_to_end(&mut out)
            .await
            .expect("short lines pass");
        assert_eq!(out, data);
    }

    #[tokio::test]
    async fn capped_lines_pass_a_line_of_exactly_the_limit() {
        let mut data = vec![b'x'; MAX_MESSAGE_BYTES];
        data.push(b'\n');
        let mut reader = CappedLines::new(&data[..]);
        let mut out = Vec::new();
        reader.read_to_end(&mut out).await.expect("limit passes");
        assert_eq!(out.len(), data.len());
    }

    #[tokio::test]
    async fn capped_lines_fail_on_a_300_kib_line() {
        let mut data = b"{\"ok\":true}\n".to_vec();
        data.extend(std::iter::repeat_n(b'x', 300 * 1024));
        data.push(b'\n');
        let mut reader = CappedLines::new(&data[..]);
        let mut out = Vec::new();
        let err = reader.read_to_end(&mut out).await.expect_err("too long");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        // It stays failed.
        let mut byte = [0u8; 1];
        let err = reader.read(&mut byte).await.expect_err("still failed");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[tokio::test]
    async fn capped_lines_count_across_reads() {
        // The long line arrives in small pieces; the count carries over.
        let (mut tx, rx) = tokio::io::duplex(1024);
        let writer = tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let chunk = vec![b'y'; 1000];
            for _ in 0..300 {
                if tx.write_all(&chunk).await.is_err() {
                    break;
                }
            }
        });
        let mut reader = CappedLines::new(rx);
        let mut out = Vec::new();
        let err = reader.read_to_end(&mut out).await.expect_err("too long");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        drop(reader);
        let _ = writer.await;
    }
}
