//! The transfer service: a small tokio runtime on its own thread that runs
//! probes and boosted downloads. The engine starts, pauses and cancels jobs
//! through `Booster` and `JobHandle` and hears back through `JobEvent`s.
//! Events never carry a URL.

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::watch::error::RecvError;
use tokio::sync::{oneshot, watch, OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinSet;
use zephium_core::downloads::DownloadError;
use zephium_core::proxy::ProxyServer;

use crate::fetch::{self, PartCtx, PartEnd};
use crate::journal::Journal;
use crate::limit::RateLimit;
use crate::probe::{DeclineReason, ProbeVerdict};

/// Jobs that run at once; later ones wait for a permit.
const MAX_JOBS: usize = 4;
/// Open connections over all jobs.
const MAX_CONNECTIONS: usize = 16;
const PROGRESS_EVERY: Duration = Duration::from_millis(200);
const JOURNAL_EVERY: Duration = Duration::from_secs(2);

/// What a boosted download needs to reach the server.
#[derive(Clone)]
pub struct BoostRequest {
    pub url: url::Url,
    pub cookie: Option<String>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub proxy: Option<ProxyServer>,
    pub expected_total: Option<u64>,
    pub expected_mime: Option<String>,
}

impl fmt::Debug for BoostRequest {
    // The URL and the cookie are private, so nothing is printed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BoostRequest { .. }")
    }
}

/// Why a job stopped without failing; it can be resumed from its journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseReason {
    User,
    ConnectionLost,
    Authentication,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobEvent {
    Progress {
        received: u64,
        total: u64,
        connections: u8,
    },
    Journal(Journal),
    Paused(PauseReason),
    Finished {
        bytes: u64,
    },
    Failed(DownloadError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    Run,
    Pause,
    Cancel,
}

/// Controls one running job. Dropping the handle cancels the job.
pub struct JobHandle {
    control: watch::Sender<Control>,
    /// Disconnects once the job has ended and closed its file.
    closed: std::sync::mpsc::Receiver<()>,
}

/// A cancelled job that may still be closing its file.
pub struct JobStopped {
    closed: std::sync::mpsc::Receiver<()>,
}

impl JobStopped {
    /// Block until the job has closed its file, at most `timeout`. True when
    /// it has; false when it is still running after `timeout`.
    pub fn wait(self, timeout: Duration) -> bool {
        matches!(
            self.closed.recv_timeout(timeout),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        )
    }
}

impl JobHandle {
    /// Stop the transfer; the job ends with a final journal and
    /// `Paused(User)`.
    pub fn pause(&self) {
        self.control.send_if_modified(|control| {
            let change = *control == Control::Run;
            if change {
                *control = Control::Pause;
            }
            change
        });
    }

    /// Stop the transfer without any further event.
    pub fn cancel(&self) {
        self.control.send_replace(Control::Cancel);
    }

    /// Cancel the job and keep a way to wait until its file is closed, so
    /// the file can be deleted after it.
    pub fn stop(mut self) -> JobStopped {
        let (_, unused) = std::sync::mpsc::channel();
        let closed = std::mem::replace(&mut self.closed, unused);
        // Dropping the handle cancels the job.
        drop(self);
        JobStopped { closed }
    }
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

struct Limits {
    jobs: Arc<Semaphore>,
    connections: Arc<Semaphore>,
}

type Events = Box<dyn Fn(JobEvent) + Send + Sync>;

/// The transfer service. Dropping it stops its thread and every job.
pub struct Booster {
    handle: tokio::runtime::Handle,
    limits: Arc<Limits>,
    shutdown: Mutex<Option<oneshot::Sender<()>>>,
}

impl Booster {
    /// Start the service thread with a two-worker runtime.
    pub fn start() -> io::Result<Booster> {
        let (ready, started) = std::sync::mpsc::channel::<io::Result<tokio::runtime::Handle>>();
        let (shutdown, stop) = oneshot::channel::<()>();
        std::thread::Builder::new()
            .name("zephium-download-booster".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_name("zephium-booster-worker")
                    .enable_all()
                    .build();
                match runtime {
                    Ok(runtime) => {
                        let _ = ready.send(Ok(runtime.handle().clone()));
                        runtime.block_on(async {
                            let _ = stop.await;
                        });
                    }
                    Err(error) => {
                        let _ = ready.send(Err(error));
                    }
                }
            })?;
        let handle = started
            .recv()
            .map_err(|_| io::Error::other("the booster thread ended early"))??;
        Ok(Booster {
            handle,
            limits: Arc::new(Limits {
                jobs: Arc::new(Semaphore::new(MAX_JOBS)),
                connections: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
            }),
            shutdown: Mutex::new(Some(shutdown)),
        })
    }

    /// Ask the server whether the download may be boosted.
    /// `done` is called exactly once, also when the service stops first
    /// (then with a network decline).
    pub fn probe(&self, request: BoostRequest, done: impl FnOnce(ProbeVerdict) + Send + 'static) {
        let answer = Answer(Some(done));
        self.handle.spawn(async move {
            let verdict = fetch::probe(&request).await;
            answer.give(verdict);
        });
    }

    /// Fetch the file in parallel Range parts, continuing from `journal`.
    pub fn run(
        &self,
        request: BoostRequest,
        payload: PathBuf,
        journal: Journal,
        limit: RateLimit,
        events: Events,
    ) -> JobHandle {
        let (control, receiver) = watch::channel(Control::Run);
        let (closing, closed) = std::sync::mpsc::channel();
        let limits = self.limits.clone();
        self.handle.spawn(async move {
            // Dropped after the job and everything it holds, its file too.
            let _closing: std::sync::mpsc::Sender<()> = closing;
            job_parts(limits, request, payload, journal, limit, events, receiver).await;
        });
        JobHandle { control, closed }
    }

    /// Fetch the file in one plain stream, without Range and without a
    /// journal. A paused single stream cannot be resumed.
    pub fn run_single(
        &self,
        request: BoostRequest,
        payload: PathBuf,
        limit: RateLimit,
        events: Events,
    ) -> JobHandle {
        let (control, receiver) = watch::channel(Control::Run);
        let (closing, closed) = std::sync::mpsc::channel();
        let limits = self.limits.clone();
        self.handle.spawn(async move {
            let _closing: std::sync::mpsc::Sender<()> = closing;
            job_single(limits, request, payload, limit, events, receiver).await;
        });
        JobHandle { control, closed }
    }
}

/// Answers a probe exactly once: with its verdict, or with a network decline
/// when the probe is dropped unanswered (the service stopped).
struct Answer<F: FnOnce(ProbeVerdict)>(Option<F>);

impl<F: FnOnce(ProbeVerdict)> Answer<F> {
    fn give(mut self, verdict: ProbeVerdict) {
        if let Some(done) = self.0.take() {
            done(verdict);
        }
    }
}

impl<F: FnOnce(ProbeVerdict)> Drop for Answer<F> {
    fn drop(&mut self) {
        if let Some(done) = self.0.take() {
            done(ProbeVerdict::Decline(DeclineReason::Network));
        }
    }
}

impl Drop for Booster {
    fn drop(&mut self) {
        let sender = self
            .shutdown
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        drop(sender);
    }
}

fn control_of(receiver: &mut watch::Receiver<Control>, changed: Result<(), RecvError>) -> Control {
    match changed {
        Ok(()) => *receiver.borrow_and_update(),
        Err(_) => Control::Cancel,
    }
}

/// Wait for a permit; `Err` carries the pause or cancel that came first.
async fn wait_turn(
    semaphore: &Arc<Semaphore>,
    receiver: &mut watch::Receiver<Control>,
) -> Result<OwnedSemaphorePermit, Control> {
    let current = *receiver.borrow_and_update();
    if current != Control::Run {
        return Err(current);
    }
    tokio::select! {
        permit = semaphore.clone().acquire_owned() => permit.map_err(|_| Control::Cancel),
        changed = receiver.changed() => Err(control_of(receiver, changed)),
    }
}

fn decline_error(reason: DeclineReason) -> DownloadError {
    match reason {
        DeclineReason::Proxy | DeclineReason::Scheme => DownloadError::Unsupported,
        _ => DownloadError::Network,
    }
}

enum Stop {
    Control(Control),
    AllDone,
    Part(PartEnd),
}

async fn job_parts(
    limits: Arc<Limits>,
    request: BoostRequest,
    payload: PathBuf,
    mut base: Journal,
    limit: RateLimit,
    events: Events,
    mut receiver: watch::Receiver<Control>,
) {
    if !base.validate() {
        events(JobEvent::Failed(DownloadError::Invalid));
        return;
    }
    base.user_paused = false;
    let _job_permit = match wait_turn(&limits.jobs, &mut receiver).await {
        Ok(permit) => permit,
        Err(Control::Pause) => {
            let mut journal = base.clone();
            journal.user_paused = true;
            events(JobEvent::Journal(journal));
            events(JobEvent::Paused(PauseReason::User));
            return;
        }
        Err(_) => return,
    };
    let client = match crate::client::client(&request) {
        Ok(client) => client,
        Err(reason) => {
            events(JobEvent::Failed(decline_error(reason)));
            return;
        }
    };
    let total = base.total;
    let file = match tokio::task::block_in_place(|| fetch::open_payload(&payload, Some(total))) {
        Ok(file) => file,
        Err(error) => {
            events(JobEvent::Failed(fetch::storage_error(&error)));
            return;
        }
    };
    let open_parts = base
        .parts
        .iter()
        .filter(|part| part.next <= part.end)
        .count()
        .max(1);
    let ctx = Arc::new(PartCtx {
        client,
        request,
        file: Arc::new(file),
        validator: base.validator.clone(),
        total,
        parts: Mutex::new(base.parts.clone()),
        limit,
        connections: limits.connections.clone(),
        active: AtomicUsize::new(0),
        slots: Arc::new(Semaphore::new(open_parts)),
        allowed: AtomicUsize::new(open_parts),
    });
    let mut set = JoinSet::new();
    for (index, part) in base.parts.iter().enumerate() {
        if part.next <= part.end {
            set.spawn(fetch::run_part(ctx.clone(), index));
        }
    }
    let mut tick = tokio::time::interval(PROGRESS_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_journal = Instant::now();
    let initial = *receiver.borrow_and_update();
    let stop = if initial != Control::Run {
        Stop::Control(initial)
    } else {
        loop {
            tokio::select! {
                changed = receiver.changed() => {
                    let control = control_of(&mut receiver, changed);
                    if control != Control::Run {
                        break Stop::Control(control);
                    }
                }
                joined = set.join_next() => match joined {
                    None => break Stop::AllDone,
                    Some(Ok(PartEnd::Done)) => {
                        events(JobEvent::Journal(fetch::snapshot(&base, &ctx.parts())));
                        last_journal = Instant::now();
                    }
                    Some(Ok(end)) => break Stop::Part(end),
                    Some(Err(_)) => break Stop::Part(PartEnd::Failed(DownloadError::Runtime)),
                },
                _ = tick.tick() => {
                    let received = fetch::snapshot(&base, &ctx.parts()).received();
                    let active = ctx.active.load(Ordering::Relaxed);
                    events(JobEvent::Progress {
                        received,
                        total,
                        connections: active.min(usize::from(u8::MAX)) as u8,
                    });
                    if last_journal.elapsed() >= JOURNAL_EVERY {
                        events(JobEvent::Journal(fetch::snapshot(&base, &ctx.parts())));
                        last_journal = Instant::now();
                    }
                }
            }
        }
    };
    if !matches!(stop, Stop::AllDone) {
        set.abort_all();
        while set.join_next().await.is_some() {}
    }
    drop(set);
    let parts = ctx.parts().clone();
    let finished = matches!(stop, Stop::AllDone).then(|| {
        tokio::task::block_in_place(|| {
            ctx.file.sync_all()?;
            ctx.file.metadata().map(|metadata| metadata.len())
        })
    });
    // Every part has ended: this closes the file before the engine hears the
    // outcome, so it may publish, continue or delete it at once.
    drop(ctx);
    match stop {
        Stop::Control(Control::Cancel | Control::Run) => {}
        Stop::Control(Control::Pause) => {
            let mut journal = fetch::snapshot(&base, &parts);
            journal.user_paused = true;
            events(JobEvent::Journal(journal));
            events(JobEvent::Paused(PauseReason::User));
        }
        Stop::Part(PartEnd::Paused(reason)) => {
            events(JobEvent::Journal(fetch::snapshot(&base, &parts)));
            events(JobEvent::Paused(reason));
        }
        Stop::Part(PartEnd::Failed(error)) => events(JobEvent::Failed(error)),
        Stop::Part(PartEnd::Done) => events(JobEvent::Failed(DownloadError::Runtime)),
        Stop::AllDone => match finished.unwrap_or(Ok(0)) {
            Ok(length) if length == total => {
                events(JobEvent::Progress {
                    received: total,
                    total,
                    connections: 0,
                });
                events(JobEvent::Finished { bytes: total });
            }
            Ok(_) => events(JobEvent::Failed(DownloadError::Integrity)),
            Err(error) => events(JobEvent::Failed(fetch::storage_error(&error))),
        },
    }
}

async fn job_single(
    limits: Arc<Limits>,
    request: BoostRequest,
    payload: PathBuf,
    limit: RateLimit,
    events: Events,
    mut receiver: watch::Receiver<Control>,
) {
    let _job_permit = match wait_turn(&limits.jobs, &mut receiver).await {
        Ok(permit) => permit,
        Err(Control::Pause) => {
            events(JobEvent::Paused(PauseReason::User));
            return;
        }
        Err(_) => return,
    };
    let _connection_permit = match wait_turn(&limits.connections, &mut receiver).await {
        Ok(permit) => permit,
        Err(Control::Pause) => {
            events(JobEvent::Paused(PauseReason::User));
            return;
        }
        Err(_) => return,
    };
    let client = match crate::client::client(&request) {
        Ok(client) => client,
        Err(reason) => {
            events(JobEvent::Failed(decline_error(reason)));
            return;
        }
    };
    let file = match tokio::task::block_in_place(|| fetch::open_payload(&payload, None)) {
        Ok(file) => file,
        Err(error) => {
            events(JobEvent::Failed(fetch::storage_error(&error)));
            return;
        }
    };
    let received = AtomicU64::new(0);
    let total = AtomicU64::new(0);
    let transfer = fetch::run_single_stream(&client, &request, &file, &limit, &received, &total);
    tokio::pin!(transfer);
    let mut tick = tokio::time::interval(PROGRESS_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            result = &mut transfer => {
                match result {
                    Ok(bytes) => events(JobEvent::Finished { bytes }),
                    Err(error) => events(JobEvent::Failed(error)),
                }
                return;
            }
            changed = receiver.changed() => {
                match control_of(&mut receiver, changed) {
                    Control::Run => {}
                    Control::Pause => {
                        events(JobEvent::Paused(PauseReason::User));
                        return;
                    }
                    Control::Cancel => return,
                }
            }
            _ = tick.tick() => events(JobEvent::Progress {
                received: received.load(Ordering::Relaxed),
                total: total.load(Ordering::Relaxed),
                connections: 1,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

    use super::*;
    use crate::journal::JOURNAL_VERSION;
    use crate::plan::plan_parts;

    const MIB: u64 = 1024 * 1024;

    fn body_byte(index: u64) -> u8 {
        (index.wrapping_mul(31) ^ (index >> 8)) as u8
    }

    fn fill(start: u64, buffer: &mut [u8]) {
        for (offset, byte) in buffer.iter_mut().enumerate() {
            *byte = body_byte(start + offset as u64);
        }
    }

    struct Cfg {
        total: u64,
        ranges: bool,
        etag: Mutex<String>,
        drop_once: AtomicBool,
        forbid_ranges: AtomicBool,
        chunk_delay_ms: AtomicU64,
        /// Most Range answers served at once; more are answered 429. 0: any.
        max_parallel: AtomicUsize,
        parallel: AtomicUsize,
        crowded: AtomicUsize,
        /// The next Range request is answered 503 with Retry-After: 1.
        unavailable_once: AtomicBool,
    }

    /// One Range answer being served, counted while it lasts.
    struct Serving<'a>(&'a AtomicUsize);

    impl Drop for Serving<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn parse_range(value: &str) -> Option<(u64, u64)> {
        let (from, to) = value.strip_prefix("bytes=")?.split_once('-')?;
        Some((from.parse().ok()?, to.parse().ok()?))
    }

    async fn serve(mut socket: TcpStream, cfg: Arc<Cfg>) {
        let mut buffer = Vec::new();
        let mut scratch = [0u8; 1024];
        while !buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            match socket.read(&mut scratch).await {
                Ok(0) | Err(_) => return,
                Ok(read) => buffer.extend_from_slice(&scratch[..read]),
            }
            if buffer.len() > 16 * 1024 {
                return;
            }
        }
        let text = String::from_utf8_lossy(&buffer).into_owned();
        let mut range_header = None;
        let mut if_range = None;
        for line in text.lines().skip(1) {
            if let Some((name, value)) = line.split_once(':') {
                match name.trim().to_ascii_lowercase().as_str() {
                    "range" => range_header = Some(value.trim().to_owned()),
                    "if-range" => if_range = Some(value.trim().to_owned()),
                    _ => {}
                }
            }
        }
        let etag = cfg.etag.lock().unwrap().clone();
        let total = cfg.total;
        let range = if cfg.ranges {
            range_header.as_deref().and_then(parse_range)
        } else {
            None
        };
        let range = range.filter(|_| if_range.as_deref().is_none_or(|value| value == etag));
        // Only real parts count, not the one-byte probe.
        let _serving = match range {
            Some((from, to)) if to.min(total - 1) > from => {
                if cfg.unavailable_once.swap(false, Ordering::SeqCst) {
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                }
                let now = cfg.parallel.fetch_add(1, Ordering::SeqCst) + 1;
                let serving = Serving(&cfg.parallel);
                let limit = cfg.max_parallel.load(Ordering::SeqCst);
                if limit > 0 && now > limit {
                    cfg.crowded.fetch_add(1, Ordering::SeqCst);
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                }
                Some(serving)
            }
            _ => None,
        };
        let (head, first, last, cut) = match range {
            Some((from, to)) => {
                let to = to.min(total - 1);
                let length = to - from + 1;
                if length > 1 && cfg.forbid_ranges.load(Ordering::SeqCst) {
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                }
                let cut = length > 1 && cfg.drop_once.swap(false, Ordering::SeqCst);
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{total}\r\n\
                     Content-Length: {length}\r\nETag: {etag}\r\nAccept-Ranges: bytes\r\n\
                     Content-Type: application/octet-stream\r\nConnection: close\r\n\r\n"
                );
                (head, from, to, cut)
            }
            None => {
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nETag: {etag}\r\n\
                     Content-Type: application/octet-stream\r\nConnection: close\r\n\r\n"
                );
                (head, 0, total - 1, false)
            }
        };
        if socket.write_all(head.as_bytes()).await.is_err() {
            return;
        }
        let stop = if cut {
            first + (last - first).div_ceil(2)
        } else {
            last + 1
        };
        let mut position = first;
        let mut chunk = vec![0u8; 32 * 1024];
        while position < stop {
            let length = (stop - position).min(chunk.len() as u64) as usize;
            fill(position, &mut chunk[..length]);
            if socket.write_all(&chunk[..length]).await.is_err() {
                return;
            }
            position += length as u64;
            let delay = cfg.chunk_delay_ms.load(Ordering::Relaxed);
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
        }
        let _ = socket.shutdown().await;
    }

    async fn start_server(total: u64, ranges: bool) -> (SocketAddr, Arc<Cfg>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let cfg = Arc::new(Cfg {
            total,
            ranges,
            etag: Mutex::new("\"v1\"".into()),
            drop_once: AtomicBool::new(false),
            forbid_ranges: AtomicBool::new(false),
            chunk_delay_ms: AtomicU64::new(0),
            max_parallel: AtomicUsize::new(0),
            parallel: AtomicUsize::new(0),
            crowded: AtomicUsize::new(0),
            unavailable_once: AtomicBool::new(false),
        });
        let shared = cfg.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                tokio::spawn(serve(socket, shared.clone()));
            }
        });
        (address, cfg)
    }

    fn request(address: SocketAddr) -> BoostRequest {
        BoostRequest {
            url: url::Url::parse(&format!("http://{address}/file.bin")).unwrap(),
            cookie: None,
            user_agent: None,
            referer: None,
            proxy: None,
            expected_total: None,
            expected_mime: None,
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "zephium-booster-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn assert_identical(path: &std::path::Path, total: u64) {
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(bytes.len() as u64, total);
        let mut expected = vec![0u8; total as usize];
        fill(0, &mut expected);
        assert!(bytes == expected, "payload differs from the served body");
    }

    async fn probe_of(booster: &Booster, request: BoostRequest) -> ProbeVerdict {
        let (sender, receiver) = oneshot::channel();
        booster.probe(request, move |verdict| {
            let _ = sender.send(verdict);
        });
        tokio::time::timeout(Duration::from_secs(15), receiver)
            .await
            .unwrap()
            .unwrap()
    }

    fn collector() -> (Events, UnboundedReceiver<JobEvent>) {
        let (sender, receiver) = unbounded_channel();
        (
            Box::new(move |event| {
                let _ = sender.send(event);
            }),
            receiver,
        )
    }

    fn terminal(event: &JobEvent) -> bool {
        matches!(
            event,
            JobEvent::Paused(_) | JobEvent::Finished { .. } | JobEvent::Failed(_)
        )
    }

    async fn next_event(receiver: &mut UnboundedReceiver<JobEvent>) -> JobEvent {
        tokio::time::timeout(Duration::from_secs(60), receiver.recv())
            .await
            .expect("no event in time")
            .expect("event channel closed")
    }

    async fn until_end(receiver: &mut UnboundedReceiver<JobEvent>) -> Vec<JobEvent> {
        let mut seen = Vec::new();
        loop {
            let event = next_event(receiver).await;
            let end = terminal(&event);
            seen.push(event);
            if end {
                return seen;
            }
        }
    }

    fn journal_for(request: &BoostRequest, verdict: ProbeVerdict, parts: usize) -> Journal {
        let ProbeVerdict::Boost { total, validator } = verdict else {
            panic!("expected a boost verdict, got {verdict:?}");
        };
        Journal {
            v: JOURNAL_VERSION,
            url: request.url.to_string(),
            validator,
            total,
            parts: plan_parts(total, parts),
            user_paused: false,
            scheduled_at: None,
        }
    }

    #[tokio::test]
    async fn booster_probe_then_four_parts_are_byte_identical() {
        let (address, _cfg) = start_server(6 * MIB, true).await;
        let booster = Booster::start().unwrap();
        let request = request(address);
        let verdict = probe_of(&booster, request.clone()).await;
        let journal = journal_for(&request, verdict, 4);
        assert_eq!(journal.parts.len(), 4);
        let dir = temp_dir("four-parts");
        let payload = dir.join("file.bin");
        let (events, mut receiver) = collector();
        let _handle = booster.run(
            request,
            payload.clone(),
            journal,
            RateLimit::new(None),
            events,
        );
        let seen = until_end(&mut receiver).await;
        assert_eq!(seen.last(), Some(&JobEvent::Finished { bytes: 6 * MIB }));
        assert_identical(&payload, 6 * MIB);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn booster_server_without_ranges_declines() {
        let (address, _cfg) = start_server(6 * MIB, false).await;
        let booster = Booster::start().unwrap();
        let verdict = probe_of(&booster, request(address)).await;
        assert_eq!(verdict, ProbeVerdict::Decline(DeclineReason::NoRanges));
    }

    #[tokio::test]
    async fn booster_dropped_connection_is_retried() {
        let (address, cfg) = start_server(6 * MIB, true).await;
        let booster = Booster::start().unwrap();
        let request = request(address);
        let verdict = probe_of(&booster, request.clone()).await;
        let journal = journal_for(&request, verdict, 4);
        cfg.drop_once.store(true, Ordering::SeqCst);
        let dir = temp_dir("drop");
        let payload = dir.join("file.bin");
        let (events, mut receiver) = collector();
        let _handle = booster.run(
            request,
            payload.clone(),
            journal,
            RateLimit::new(None),
            events,
        );
        let seen = until_end(&mut receiver).await;
        assert_eq!(seen.last(), Some(&JobEvent::Finished { bytes: 6 * MIB }));
        assert!(
            !cfg.drop_once.load(Ordering::SeqCst),
            "the drop never happened"
        );
        assert_identical(&payload, 6 * MIB);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn booster_changed_etag_fails_with_integrity() {
        let (address, cfg) = start_server(6 * MIB, true).await;
        let booster = Booster::start().unwrap();
        let request = request(address);
        let verdict = probe_of(&booster, request.clone()).await;
        let journal = journal_for(&request, verdict, 4);
        *cfg.etag.lock().unwrap() = "\"v2\"".into();
        let dir = temp_dir("etag");
        let (events, mut receiver) = collector();
        let _handle = booster.run(
            request,
            dir.join("file.bin"),
            journal,
            RateLimit::new(None),
            events,
        );
        let seen = until_end(&mut receiver).await;
        assert_eq!(
            seen.last(),
            Some(&JobEvent::Failed(DownloadError::Integrity))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn booster_forbidden_part_pauses_for_authentication() {
        let (address, cfg) = start_server(6 * MIB, true).await;
        let booster = Booster::start().unwrap();
        let request = request(address);
        let verdict = probe_of(&booster, request.clone()).await;
        let journal = journal_for(&request, verdict, 4);
        cfg.forbid_ranges.store(true, Ordering::SeqCst);
        let dir = temp_dir("forbidden");
        let (events, mut receiver) = collector();
        let _handle = booster.run(
            request,
            dir.join("file.bin"),
            journal,
            RateLimit::new(None),
            events,
        );
        let seen = until_end(&mut receiver).await;
        assert_eq!(
            seen.last(),
            Some(&JobEvent::Paused(PauseReason::Authentication))
        );
        assert!(seen
            .iter()
            .any(|event| matches!(event, JobEvent::Journal(_))));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn booster_pause_keeps_progress_and_resumes_byte_identical() {
        let (address, cfg) = start_server(6 * MIB, true).await;
        let booster = Booster::start().unwrap();
        let request = request(address);
        let verdict = probe_of(&booster, request.clone()).await;
        let journal = journal_for(&request, verdict, 4);
        cfg.chunk_delay_ms.store(40, Ordering::Relaxed);
        let dir = temp_dir("pause");
        let payload = dir.join("file.bin");
        let (events, mut receiver) = collector();
        let handle = booster.run(
            request.clone(),
            payload.clone(),
            journal,
            RateLimit::new(None),
            events,
        );
        let mut seen = Vec::new();
        loop {
            let event = next_event(&mut receiver).await;
            let started = matches!(event, JobEvent::Progress { received, .. } if received > 0);
            seen.push(event);
            if started {
                break;
            }
        }
        handle.pause();
        seen.extend(until_end(&mut receiver).await);
        assert_eq!(seen.last(), Some(&JobEvent::Paused(PauseReason::User)));
        let mut journal = seen
            .iter()
            .rev()
            .find_map(|event| match event {
                JobEvent::Journal(journal) => Some(journal.clone()),
                _ => None,
            })
            .expect("a journal before the pause");
        assert!(journal.received() > 0 && !journal.complete());
        assert!(journal.user_paused);
        cfg.chunk_delay_ms.store(0, Ordering::Relaxed);
        journal.user_paused = false;
        let (events, mut receiver) = collector();
        let _handle = booster.run(
            request,
            payload.clone(),
            journal,
            RateLimit::new(None),
            events,
        );
        let seen = until_end(&mut receiver).await;
        assert_eq!(seen.last(), Some(&JobEvent::Finished { bytes: 6 * MIB }));
        assert_identical(&payload, 6 * MIB);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn booster_too_many_connections_lowers_the_parts_and_finishes_byte_identical() {
        let (address, cfg) = start_server(6 * MIB, true).await;
        let booster = Booster::start().unwrap();
        let request = request(address);
        let verdict = probe_of(&booster, request.clone()).await;
        let journal = journal_for(&request, verdict, 8);
        assert!(journal.parts.len() > 2);
        // More than two parallel ranges are answered 429.
        cfg.max_parallel.store(2, Ordering::SeqCst);
        cfg.chunk_delay_ms.store(2, Ordering::Relaxed);
        let dir = temp_dir("crowded");
        let payload = dir.join("file.bin");
        let (events, mut receiver) = collector();
        let _handle = booster.run(
            request,
            payload.clone(),
            journal,
            RateLimit::new(None),
            events,
        );
        let seen = until_end(&mut receiver).await;
        assert_eq!(seen.last(), Some(&JobEvent::Finished { bytes: 6 * MIB }));
        assert!(
            cfg.crowded.load(Ordering::SeqCst) > 0,
            "the server never refused a connection"
        );
        assert_identical(&payload, 6 * MIB);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn booster_unavailable_once_with_retry_after_finishes() {
        let (address, cfg) = start_server(6 * MIB, true).await;
        let booster = Booster::start().unwrap();
        let request = request(address);
        let verdict = probe_of(&booster, request.clone()).await;
        let journal = journal_for(&request, verdict, 4);
        cfg.unavailable_once.store(true, Ordering::SeqCst);
        let dir = temp_dir("unavailable");
        let payload = dir.join("file.bin");
        let (events, mut receiver) = collector();
        let _handle = booster.run(
            request,
            payload.clone(),
            journal,
            RateLimit::new(None),
            events,
        );
        let seen = until_end(&mut receiver).await;
        assert_eq!(seen.last(), Some(&JobEvent::Finished { bytes: 6 * MIB }));
        assert!(
            !cfg.unavailable_once.load(Ordering::SeqCst),
            "the 503 never happened"
        );
        assert_identical(&payload, 6 * MIB);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn booster_stopped_job_closes_its_file() {
        let (address, cfg) = start_server(6 * MIB, true).await;
        let booster = Booster::start().unwrap();
        let request = request(address);
        let verdict = probe_of(&booster, request.clone()).await;
        let journal = journal_for(&request, verdict, 4);
        cfg.chunk_delay_ms.store(40, Ordering::Relaxed);
        let dir = temp_dir("stopped");
        let payload = dir.join("file.bin");
        let (events, mut receiver) = collector();
        let handle = booster.run(
            request,
            payload.clone(),
            journal,
            RateLimit::new(None),
            events,
        );
        loop {
            if matches!(next_event(&mut receiver).await, JobEvent::Progress { received, .. } if received > 0)
            {
                break;
            }
        }
        let stopped = handle.stop();
        assert!(
            tokio::task::spawn_blocking(move || stopped.wait(Duration::from_secs(10)))
                .await
                .unwrap()
        );
        // Closed: the file can be removed at once, on Windows too.
        std::fs::remove_file(&payload).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn booster_probe_answers_when_the_service_stops_first() {
        let booster = Booster::start().unwrap();
        let (sender, receiver) = oneshot::channel();
        // Nothing listens on port 9 of a non-routable test address, but the
        // service is dropped before the probe can finish anyway.
        let request = BoostRequest {
            url: url::Url::parse("http://192.0.2.1:9/file.bin").unwrap(),
            ..request("127.0.0.1:1".parse().unwrap())
        };
        booster.probe(request, move |verdict| {
            let _ = sender.send(verdict);
        });
        drop(booster);
        let verdict = tokio::time::timeout(Duration::from_secs(15), receiver)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(verdict, ProbeVerdict::Decline(_)));
    }

    #[tokio::test]
    async fn booster_speed_limit_slows_the_transfer() {
        let (address, _cfg) = start_server(MIB, false).await;
        let booster = Booster::start().unwrap();
        let dir = temp_dir("limit");
        let payload = dir.join("file.bin");
        let limit = RateLimit::new(Some(512));
        // Spend the first second's budget, so the whole MiB is paced.
        let _ = limit.take(512 * 1024, Instant::now());
        let (events, mut receiver) = collector();
        let started = Instant::now();
        let _handle = booster.run_single(request(address), payload.clone(), limit, events);
        let seen = until_end(&mut receiver).await;
        assert_eq!(seen.last(), Some(&JobEvent::Finished { bytes: MIB }));
        assert!(
            started.elapsed() >= Duration::from_millis(1500),
            "took {:?}",
            started.elapsed()
        );
        assert_identical(&payload, MIB);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn booster_single_stream_without_ranges_is_byte_identical() {
        let (address, _cfg) = start_server(6 * MIB, false).await;
        let booster = Booster::start().unwrap();
        let dir = temp_dir("single");
        let payload = dir.join("file.bin");
        let (events, mut receiver) = collector();
        let _handle = booster.run_single(
            request(address),
            payload.clone(),
            RateLimit::new(None),
            events,
        );
        let seen = until_end(&mut receiver).await;
        assert_eq!(seen.last(), Some(&JobEvent::Finished { bytes: 6 * MIB }));
        assert_identical(&payload, 6 * MIB);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn booster_request_debug_hides_url_and_cookie() {
        let request = BoostRequest {
            url: url::Url::parse("https://secret-host.example/private/path?token=abc").unwrap(),
            cookie: Some("session=cookie-secret".into()),
            user_agent: Some("agent-secret".into()),
            referer: Some("https://referer-secret.example/".into()),
            proxy: None,
            expected_total: None,
            expected_mime: None,
        };
        let text = format!("{request:?}");
        for secret in [
            "secret-host",
            "private",
            "token",
            "cookie-secret",
            "agent-secret",
            "referer-secret",
        ] {
            assert!(!text.contains(secret), "{text}");
        }
    }
}
