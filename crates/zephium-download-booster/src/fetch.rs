//! The network and file work of a boosted download: the probe, one Range
//! part with its retries, and the plain single stream. Nothing here logs or
//! returns a URL.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use reqwest::header::{CONTENT_RANGE, IF_RANGE, RANGE, RETRY_AFTER};
use reqwest::{Client, StatusCode};
use tokio::sync::Semaphore;
use zephium_core::downloads::DownloadError;

use crate::client::decorate;
use crate::journal::{Journal, Validator};
use crate::limit::RateLimit;
use crate::plan::{backoff, PartRange, MAX_RETRIES};
use crate::probe::{judge, DeclineReason, ProbeVerdict};
use crate::runtime::{BoostRequest, PauseReason};

const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
/// Wait after a "too many connections" answer that names no time.
const CROWDED_WAIT: Duration = Duration::from_secs(1);
/// Longest Retry-After honoured.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(30);

/// The seconds of a `Retry-After` value, capped at 30 s. The date form and
/// anything else unreadable count as not given.
pub(crate) fn retry_after(value: Option<&str>) -> Option<Duration> {
    let value = value?.trim();
    if value.is_empty() || value.len() > 10 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds: u64 = value.parse().ok()?;
    Some(Duration::from_secs(seconds).min(MAX_RETRY_AFTER))
}

/// Lower the connections a job may open by one, never below one. True when
/// it was lowered.
pub(crate) fn lower_allowed(allowed: &AtomicUsize) -> bool {
    allowed
        .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |current| {
            (current > 1).then(|| current - 1)
        })
        .is_ok()
}

/// The probe: one `Range: bytes=0-0` request, judged by `probe::judge`.
pub(crate) async fn probe(request: &BoostRequest) -> ProbeVerdict {
    let client = match crate::client::client(request) {
        Ok(client) => client,
        Err(reason) => return ProbeVerdict::Decline(reason),
    };
    let builder = decorate(client.get(request.url.clone()), request).header(RANGE, "bytes=0-0");
    let response = match tokio::time::timeout(PROBE_TIMEOUT, builder.send()).await {
        Err(_) => return ProbeVerdict::Decline(DeclineReason::Timeout),
        Ok(Err(error)) if error.is_timeout() => {
            return ProbeVerdict::Decline(DeclineReason::Timeout)
        }
        Ok(Err(error)) if error.is_redirect() => {
            return ProbeVerdict::Decline(DeclineReason::Refused)
        }
        Ok(Err(error)) => {
            crate::diagnostics::note(format_args!(
                "downloads: booster probe network decline ({})",
                error_kind(&error)
            ));
            return ProbeVerdict::Decline(DeclineReason::Network);
        }
        Ok(Ok(response)) => response,
    };
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.as_str().to_owned(), value.to_owned()))
        })
        .collect();
    judge(
        response.status().as_u16(),
        &headers,
        request.expected_total,
        request.expected_mime.as_deref(),
    )
}

/// Open the payload without truncating, so a resumed download keeps its
/// bytes. `total` sizes the file up front.
pub(crate) fn open_payload(path: &Path, total: Option<u64>) -> io::Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(total.is_none())
        .open(path)?;
    if let Some(total) = total {
        file.set_len(total)?;
    }
    Ok(file)
}

/// Write all of `bytes` at `offset` without moving a shared cursor.
#[cfg(windows)]
pub(crate) fn write_all_at(file: &File, bytes: &[u8], offset: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    let (mut bytes, mut offset) = (bytes, offset);
    while !bytes.is_empty() {
        let written = file.seek_write(bytes, offset)?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        bytes = &bytes[written..];
        offset += written as u64;
    }
    Ok(())
}

/// Write all of `bytes` at `offset` without moving a shared cursor.
#[cfg(unix)]
pub(crate) fn write_all_at(file: &File, bytes: &[u8], offset: u64) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.write_all_at(bytes, offset)
}

/// Map a file error to the download error the person sees.
pub(crate) fn storage_error(error: &io::Error) -> DownloadError {
    match error.kind() {
        io::ErrorKind::StorageFull => DownloadError::DiskFull,
        io::ErrorKind::PermissionDenied => DownloadError::Permission,
        _ => DownloadError::Storage,
    }
}

/// A network error as closed words for diagnostics: the reqwest kind and, when
/// the source chain holds one, the io kind. Never the error text, which can
/// carry the address.
pub(crate) fn error_kind(error: &reqwest::Error) -> String {
    let kind = if error.is_timeout() {
        "timeout"
    } else if error.is_connect() {
        "connect"
    } else if error.is_request() {
        "request"
    } else if error.is_body() {
        "body"
    } else if error.is_decode() {
        "decode"
    } else if error.is_builder() {
        "builder"
    } else if error.is_redirect() {
        "redirect"
    } else if error.is_status() {
        "status"
    } else {
        "other"
    };
    let mut io_kind = None;
    let mut cause: Option<&(dyn std::error::Error + 'static)> = std::error::Error::source(error);
    while let Some(current) = cause {
        if let Some(io_error) = current.downcast_ref::<io::Error>() {
            io_kind = Some(io_error.kind());
            break;
        }
        cause = current.source();
    }
    match io_kind {
        Some(io_kind) => format!("kind={kind} io={io_kind:?}"),
        None => format!("kind={kind}"),
    }
}

/// How one part ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartEnd {
    Done,
    Paused(PauseReason),
    Failed(DownloadError),
}

/// Everything the parts of one download share.
pub(crate) struct PartCtx {
    pub client: Client,
    pub request: BoostRequest,
    pub file: Arc<File>,
    pub validator: Validator,
    pub total: u64,
    pub parts: Mutex<Vec<PartRange>>,
    pub limit: RateLimit,
    pub connections: Arc<Semaphore>,
    pub active: AtomicUsize,
    /// The connections this job may open; one fewer each time the server
    /// says there are too many.
    pub slots: Arc<Semaphore>,
    pub allowed: AtomicUsize,
}

impl PartCtx {
    pub fn parts(&self) -> MutexGuard<'_, Vec<PartRange>> {
        self.parts.lock().unwrap_or_else(|e| e.into_inner())
    }
}

struct Active<'a>(&'a AtomicUsize);

impl<'a> Active<'a> {
    fn enter(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::Relaxed);
        Self(counter)
    }
}

impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

enum Attempt {
    Finished,
    /// A connection problem; retry after the back-off.
    Retry {
        progressed: bool,
    },
    /// The server refused one more connection (429 or 503).
    Crowded {
        retry_after: Option<Duration>,
    },
    End(PartEnd),
}

/// Fetch one part to its end, retrying dropped connections.
pub(crate) async fn run_part(ctx: Arc<PartCtx>, index: usize) -> PartEnd {
    let mut attempt: u8 = 0;
    loop {
        let range = ctx.parts()[index];
        if range.next > range.end {
            return PartEnd::Done;
        }
        let (outcome, slot) = {
            // The job's own share first, then one of all jobs' connections.
            let Ok(slot) = ctx.slots.clone().acquire_owned().await else {
                return PartEnd::Failed(DownloadError::Runtime);
            };
            let Ok(_permit) = ctx.connections.acquire().await else {
                return PartEnd::Failed(DownloadError::Runtime);
            };
            let _active = Active::enter(&ctx.active);
            (attempt_part(&ctx, index, range).await, slot)
        };
        match outcome {
            Attempt::Finished => return PartEnd::Done,
            Attempt::End(end) => return end,
            Attempt::Crowded { retry_after } => {
                if lower_allowed(&ctx.allowed) {
                    // One connection fewer from now on; this part waits for
                    // a turn again and continues from where it was.
                    slot.forget();
                    tokio::time::sleep(retry_after.unwrap_or(CROWDED_WAIT)).await;
                    continue;
                }
                // One connection left: the parts take turns on it, and a
                // refusal there counts as a retry.
                drop(slot);
                if attempt >= MAX_RETRIES {
                    return PartEnd::Paused(PauseReason::ConnectionLost);
                }
                tokio::time::sleep(retry_after.unwrap_or_else(|| backoff(attempt))).await;
                attempt += 1;
            }
            Attempt::Retry { progressed } => {
                drop(slot);
                if progressed {
                    attempt = 0;
                }
                if attempt >= MAX_RETRIES {
                    return PartEnd::Paused(PauseReason::ConnectionLost);
                }
                tokio::time::sleep(backoff(attempt)).await;
                attempt += 1;
            }
        }
    }
}

async fn attempt_part(ctx: &PartCtx, index: usize, range: PartRange) -> Attempt {
    let (next, end) = (range.next, range.end);
    let mut builder = decorate(ctx.client.get(ctx.request.url.clone()), &ctx.request)
        .header(RANGE, format!("bytes={next}-{end}"));
    if let Some(validator) = ctx.validator.if_range() {
        builder = builder.header(IF_RANGE, validator);
    }
    let mut response = match builder.send().await {
        Ok(response) => response,
        Err(error) if error.is_builder() => {
            return Attempt::End(PartEnd::Failed(DownloadError::Invalid))
        }
        Err(error) if error.is_redirect() => {
            return Attempt::End(PartEnd::Failed(DownloadError::Server))
        }
        Err(_) => return Attempt::Retry { progressed: false },
    };
    match response.status() {
        StatusCode::PARTIAL_CONTENT => {}
        // The server ignored Range or If-Range: the file changed.
        StatusCode::OK => return Attempt::End(PartEnd::Failed(DownloadError::Integrity)),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            return Attempt::End(PartEnd::Paused(PauseReason::Authentication))
        }
        // Too many connections: this one ends and the part is fetched later.
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
            let wait = retry_after(
                response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|value| value.to_str().ok()),
            );
            return Attempt::Crowded { retry_after: wait };
        }
        status if status.is_server_error() => return Attempt::Retry { progressed: false },
        _ => return Attempt::End(PartEnd::Failed(DownloadError::Server)),
    }
    let expected = format!("bytes {next}-{end}/{}", ctx.total);
    let matches = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value == expected);
    if !matches {
        return Attempt::End(PartEnd::Failed(DownloadError::Integrity));
    }
    let mut position = next;
    let mut progressed = false;
    loop {
        match response.chunk().await {
            Ok(Some(bytes)) => {
                let length = bytes.len() as u64;
                if length > end + 1 - position {
                    return Attempt::End(PartEnd::Failed(DownloadError::Integrity));
                }
                let wait = ctx.limit.take(length, Instant::now());
                if !wait.is_zero() {
                    tokio::time::sleep(wait).await;
                }
                // The write and the advance of `next` stay together, so a
                // journal never claims bytes that were not written.
                let written = tokio::task::block_in_place(|| {
                    write_all_at(&ctx.file, &bytes, position)?;
                    ctx.parts()[index].next = position + length;
                    Ok::<(), io::Error>(())
                });
                if let Err(error) = written {
                    return Attempt::End(PartEnd::Failed(storage_error(&error)));
                }
                position += length;
                progressed = true;
                if position > end {
                    return Attempt::Finished;
                }
            }
            Ok(None) => {
                return if position > end {
                    Attempt::Finished
                } else {
                    Attempt::Retry { progressed }
                };
            }
            Err(_) => return Attempt::Retry { progressed },
        }
    }
}

/// Fetch the whole file in one stream, without Range. `total` is filled in
/// from Content-Length when the server states one. Returns the bytes written.
pub(crate) async fn run_single_stream(
    client: &Client,
    request: &BoostRequest,
    file: &File,
    limit: &RateLimit,
    received: &AtomicU64,
    total: &AtomicU64,
) -> Result<u64, DownloadError> {
    let mut response = decorate(client.get(request.url.clone()), request)
        .send()
        .await
        .map_err(|error| {
            if error.is_builder() {
                DownloadError::Invalid
            } else {
                DownloadError::ConnectionLost
            }
        })?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return Err(DownloadError::Authentication);
    }
    if status != StatusCode::OK {
        return Err(DownloadError::Server);
    }
    let expected = response.content_length();
    if let Some(expected) = expected {
        total.store(expected, Ordering::Relaxed);
    }
    let mut position: u64 = 0;
    loop {
        match response.chunk().await {
            Ok(Some(bytes)) => {
                let wait = limit.take(bytes.len() as u64, Instant::now());
                if !wait.is_zero() {
                    tokio::time::sleep(wait).await;
                }
                tokio::task::block_in_place(|| write_all_at(file, &bytes, position))
                    .map_err(|error| storage_error(&error))?;
                position += bytes.len() as u64;
                received.store(position, Ordering::Relaxed);
            }
            Ok(None) => break,
            Err(_) => return Err(DownloadError::ConnectionLost),
        }
    }
    if expected.is_some_and(|expected| expected != position) {
        return Err(DownloadError::ConnectionLost);
    }
    tokio::task::block_in_place(|| file.sync_all()).map_err(|error| storage_error(&error))?;
    Ok(position)
}

/// The journal as it stands, with the parts' current progress.
pub(crate) fn snapshot(base: &Journal, parts: &[PartRange]) -> Journal {
    Journal {
        parts: parts.to_vec(),
        ..base.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn booster_retry_after_reads_seconds_capped_at_thirty() {
        assert_eq!(retry_after(Some("1")), Some(Duration::from_secs(1)));
        assert_eq!(retry_after(Some(" 0 ")), Some(Duration::ZERO));
        assert_eq!(retry_after(Some("120")), Some(MAX_RETRY_AFTER));
        assert_eq!(retry_after(Some("99999999999999")), None);
        for value in ["", "-1", "1.5", "Wed, 21 Oct 2015 07:28:00 GMT", "soon"] {
            assert_eq!(retry_after(Some(value)), None, "{value}");
        }
        assert_eq!(retry_after(None), None);
    }

    #[test]
    fn booster_allowed_connections_never_drop_below_one() {
        let allowed = AtomicUsize::new(3);
        assert!(lower_allowed(&allowed));
        assert!(lower_allowed(&allowed));
        assert_eq!(allowed.load(Ordering::SeqCst), 1);
        assert!(!lower_allowed(&allowed));
        assert_eq!(allowed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn booster_error_kind_is_closed_words_and_never_the_address() {
        let built = reqwest::Client::new().get("not a url SECRETTOKEN").build();
        let error = built.err().expect("an invalid address must not build");
        assert!(error.is_builder());
        assert_eq!(error_kind(&error), "kind=builder");
    }
}
