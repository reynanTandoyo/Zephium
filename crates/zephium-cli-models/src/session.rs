//! Long-lived stream-json CLI session process with stall heartbeat, bounded
//! reconnect backoff, idle/pool caps, and guaranteed process-tree termination.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Notify;

use super::spawn::{self, SpawnError, SpawnedSession, Tree};
use super::CliApp;

/// Maximum bytes per output line (8 MiB).
pub const MAX_SESSION_LINE_BYTES: usize = 8 * 1024 * 1024;
/// Default working-turn stall heartbeat (60 s).
pub const DEFAULT_STALL_TIMEOUT: Duration = Duration::from_secs(60);
/// Default idle timeout before an unused warm process is retired (10 min).
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Maximum live warm processes per profile.
pub const MAX_LIVE_SESSIONS_PER_PROFILE: usize = 2;
/// Bounded reconnect backoff schedule (1 s, 4 s, 15 s; max 3 tries).
pub const RECONNECT_BACKOFF: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(4),
    Duration::from_secs(15),
];

/// Closed set of fault reasons for a CLI session process.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionFaultReason {
    NotInstalled,
    SignInNeeded,
    RateLimited,
    TimedOut,
    ProcessExited,
    ProtocolError,
    Cancelled,
}

/// What a caller's line handler reports for a single stream-json stdout line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TurnLineResult {
    /// Intermediate event; keep reading stdout for this turn.
    Continue,
    /// Final turn answer; the turn is complete and the process stays warm.
    Complete(String),
    /// Malformed or unexpected protocol line.
    ProtocolError,
}

/// Configuration for a [`SessionProcess`].
#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub app: CliApp,
    pub program: PathBuf,
    pub cwd: PathBuf,
    pub args: Vec<OsString>,
    pub extra_env: Vec<(String, String)>,
    pub stall_timeout: Duration,
    pub idle_timeout: Duration,
    pub max_line_bytes: usize,
    pub reconnect_backoff: Vec<Duration>,
}

impl SessionConfig {
    pub fn new(app: CliApp, program: PathBuf, cwd: PathBuf, args: Vec<OsString>) -> Self {
        Self {
            app,
            program,
            cwd,
            args,
            extra_env: Vec::new(),
            stall_timeout: DEFAULT_STALL_TIMEOUT,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            max_line_bytes: MAX_SESSION_LINE_BYTES,
            reconnect_backoff: RECONNECT_BACKOFF.to_vec(),
        }
    }
}

/// Plain-model stream-json CLI arguments: keeps tools, MCP servers and
/// user settings disabled in every session.
pub fn plain_session_args(
    app: CliApp,
    model: &str,
    session_id: Option<&str>,
    resume: bool,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    match app {
        CliApp::ClaudeCode => {
            args.extend([
                "-p".into(),
                "--input-format".into(),
                "stream-json".into(),
                "--output-format".into(),
                "stream-json".into(),
                "--setting-sources".into(),
                "".into(),
                "--strict-mcp-config".into(),
                "--tools".into(),
                "".into(),
                "--disable-slash-commands".into(),
                "--permission-prompts".into(),
                "none".into(),
                "--model".into(),
                model.into(),
            ]);
            if let Some(id) = session_id {
                if resume {
                    args.push("--resume".into());
                } else {
                    args.push("--session-id".into());
                }
                args.push(id.into());
            } else {
                args.push("--no-session-persistence".into());
            }
        }
        CliApp::Antigravity => {
            args.extend([
                "-p".into(),
                "--input-format".into(),
                "stream-json".into(),
                "--output-format".into(),
                "stream-json".into(),
                "--sandbox".into(),
                "--agent".into(),
                "zephium-model".into(),
                "--model".into(),
                model.into(),
            ]);
            if let Some(id) = session_id {
                args.push("--conversation".into());
                args.push(id.into());
            }
        }
        CliApp::OpenCode => {}
    }
    args
}

struct LiveChild {
    tree: Tree,
    stdin: tokio::process::ChildStdin,
    stdout: tokio::process::ChildStdout,
    pending: Vec<u8>,
    stderr_task: Option<tokio::task::JoinHandle<()>>,
}

impl LiveChild {
    fn pid(&self) -> Option<u32> {
        self.tree.child.id()
    }

    fn kill(&mut self) {
        self.tree.stop();
        if let Some(task) = self.stderr_task.take() {
            task.abort();
        }
    }
}

impl Drop for LiveChild {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Long-lived stream-json CLI process for a single conversation.
pub struct SessionProcess {
    config: SessionConfig,
    live: Option<LiveChild>,
    last_activity: Instant,
    cancelled: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
    spawn_count: usize,
}

impl SessionProcess {
    pub fn new(config: SessionConfig) -> Self {
        Self {
            config,
            live: None,
            last_activity: Instant::now(),
            cancelled: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
            spawn_count: 0,
        }
    }

    pub fn pid(&self) -> Option<u32> {
        self.live.as_ref().and_then(LiveChild::pid)
    }

    pub fn spawn_count(&self) -> usize {
        self.spawn_count
    }

    pub fn is_alive(&self) -> bool {
        self.live.is_some()
    }

    pub fn last_activity(&self) -> Instant {
        self.last_activity
    }

    pub fn is_idle_expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_activity) >= self.config.idle_timeout
    }

    /// Cancels any active turn and terminates the entire process tree immediately.
    pub fn cancel(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.cancel_notify.notify_waiters();
        self.kill();
    }

    /// Terminates the live process tree without setting the permanent cancel flag.
    pub fn kill(&mut self) {
        if let Some(mut live) = self.live.take() {
            live.kill();
        }
    }

    /// Spawns a fresh child process if none is currently running.
    pub fn connect(&mut self) -> Result<(), SessionFaultReason> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(SessionFaultReason::Cancelled);
        }
        if self.live.is_some() {
            return Ok(());
        }
        let extra: Vec<(&str, &str)> = self
            .config
            .extra_env
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let SpawnedSession {
            tree,
            stdin,
            stdout,
            mut stderr,
        } = spawn::spawn_session(
            &self.config.program,
            &self.config.args,
            &self.config.cwd,
            &extra,
        )
        .map_err(|err| match err {
            SpawnError::Spawn => SessionFaultReason::NotInstalled,
            SpawnError::Timeout => SessionFaultReason::TimedOut,
            SpawnError::TooLarge | SpawnError::Io => SessionFaultReason::ProtocolError,
        })?;
        let stderr_task = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
        });
        self.spawn_count += 1;
        self.last_activity = Instant::now();
        self.live = Some(LiveChild {
            tree,
            stdin,
            stdout,
            pending: Vec::new(),
            stderr_task: Some(stderr_task),
        });
        Ok(())
    }

    /// Sends one NDJSON turn line and reads stdout until `on_line` returns
    /// `Complete`, reconnecting with bounded backoff on process crash or stall.
    pub async fn send_turn<F>(
        &mut self,
        input_line: &[u8],
        mut on_line: F,
    ) -> Result<String, SessionFaultReason>
    where
        F: FnMut(&str) -> TurnLineResult,
    {
        let max_retries = self.config.reconnect_backoff.len();
        let mut attempt = 0usize;
        loop {
            if self.cancelled.load(Ordering::Acquire) {
                self.kill();
                return Err(SessionFaultReason::Cancelled);
            }
            if self.live.is_none() {
                self.connect()?;
            }
            match self.run_single_turn(input_line, &mut on_line).await {
                Ok(answer) => {
                    self.last_activity = Instant::now();
                    return Ok(answer);
                }
                Err(fault @ (SessionFaultReason::ProcessExited | SessionFaultReason::TimedOut)) => {
                    self.kill();
                    if self.cancelled.load(Ordering::Acquire) {
                        return Err(SessionFaultReason::Cancelled);
                    }
                    if attempt >= max_retries {
                        return Err(fault);
                    }
                    let delay = self.config.reconnect_backoff[attempt];
                    attempt += 1;
                    tokio::select! {
                        () = tokio::time::sleep(delay) => {}
                        () = self.cancel_notify.notified() => {
                            self.kill();
                            return Err(SessionFaultReason::Cancelled);
                        }
                    }
                }
                Err(fault) => {
                    self.kill();
                    return Err(fault);
                }
            }
        }
    }

    async fn run_single_turn<F>(
        &mut self,
        input_line: &[u8],
        on_line: &mut F,
    ) -> Result<String, SessionFaultReason>
    where
        F: FnMut(&str) -> TurnLineResult,
    {
        let live = self
            .live
            .as_mut()
            .ok_or(SessionFaultReason::ProcessExited)?;
        let mut payload = Vec::with_capacity(input_line.len() + 1);
        payload.extend_from_slice(input_line);
        if !payload.ends_with(b"\n") {
            payload.push(b'\n');
        }
        if live.stdin.write_all(&payload).await.is_err() || live.stdin.flush().await.is_err() {
            return Err(SessionFaultReason::ProcessExited);
        }

        let max_line = self.config.max_line_bytes;
        let stall_timeout = self.config.stall_timeout;
        let mut buf = [0u8; 8192];

        loop {
            if let Some(newline) = live.pending.iter().position(|b| *b == b'\n') {
                let raw = live.pending.drain(..=newline).collect::<Vec<u8>>();
                let line_bytes = &raw[..raw.len() - 1];
                let line = String::from_utf8_lossy(line_bytes);
                let trimmed = line.trim_end_matches('\r');
                match on_line(trimmed) {
                    TurnLineResult::Continue => continue,
                    TurnLineResult::Complete(ans) => return Ok(ans),
                    TurnLineResult::ProtocolError => return Err(SessionFaultReason::ProtocolError),
                }
            }

            let read_res = tokio::select! {
                () = self.cancel_notify.notified() => {
                    return Err(SessionFaultReason::Cancelled);
                }
                res = tokio::time::timeout(stall_timeout, live.stdout.read(&mut buf)) => {
                    match res {
                        Ok(r) => r,
                        Err(_) => return Err(SessionFaultReason::TimedOut),
                    }
                }
            };

            let n = read_res.map_err(|_| SessionFaultReason::ProcessExited)?;
            if n == 0 {
                return Err(SessionFaultReason::ProcessExited);
            }
            self.last_activity = Instant::now();
            live.pending.extend_from_slice(&buf[..n]);

            // Enforce the 8 MiB line cap even before a newline arrives.
            let line_len = live
                .pending
                .iter()
                .position(|b| *b == b'\n')
                .unwrap_or(live.pending.len());
            if line_len > max_line {
                return Err(SessionFaultReason::ProtocolError);
            }
        }
    }
}

/// Manages warm [`SessionProcess`] instances per profile, capped at
/// [`MAX_LIVE_SESSIONS_PER_PROFILE`] (evicting the oldest idle one first).
#[derive(Default)]
pub struct SessionPool {
    sessions: HashMap<String, Vec<(String, SessionProcess)>>,
}

impl SessionPool {
    /// Inserts or replaces `process` for `(profile_id, conversation_id)`,
    /// evicting and killing the oldest idle process if the profile is at cap.
    pub fn insert(&mut self, profile_id: &str, conversation_id: String, process: SessionProcess) {
        let list = self.sessions.entry(profile_id.to_owned()).or_default();
        list.retain(|(id, _)| id != &conversation_id);
        while list.len() >= MAX_LIVE_SESSIONS_PER_PROFILE {
            if let Some((idx, _)) = list
                .iter()
                .enumerate()
                .min_by_key(|(_, (_, proc_))| proc_.last_activity())
            {
                let (_, mut evicted) = list.remove(idx);
                evicted.kill();
            }
        }
        list.push((conversation_id, process));
    }

    pub fn get_mut(
        &mut self,
        profile_id: &str,
        conversation_id: &str,
    ) -> Option<&mut SessionProcess> {
        self.sessions
            .get_mut(profile_id)?
            .iter_mut()
            .find(|(id, _)| id == conversation_id)
            .map(|(_, p)| p)
    }

    pub fn remove(&mut self, profile_id: &str, conversation_id: &str) -> Option<SessionProcess> {
        let list = self.sessions.get_mut(profile_id)?;
        let idx = list.iter().position(|(id, _)| id == conversation_id)?;
        Some(list.remove(idx).1)
    }

    /// Evicts and kills all idle-expired sessions across all profiles.
    pub fn prune_idle(&mut self, now: Instant) -> usize {
        let mut removed = 0;
        for list in self.sessions.values_mut() {
            let mut i = 0;
            while i < list.len() {
                if list[i].1.is_idle_expired(now) {
                    let (_, mut proc_) = list.remove(i);
                    proc_.kill();
                    removed += 1;
                } else {
                    i += 1;
                }
            }
        }
        removed
    }

    /// Terminates every live session across all profiles (Global Stop / shutdown / private window).
    pub fn kill_all(&mut self) {
        for list in self.sessions.values_mut() {
            for (_, mut proc_) in list.drain(..) {
                proc_.kill();
            }
        }
        self.sessions.clear();
    }

    pub fn len_for_profile(&self, profile_id: &str) -> usize {
        self.sessions.get(profile_id).map_or(0, Vec::len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell_cmd(script: &str) -> (PathBuf, Vec<OsString>) {
        #[cfg(windows)]
        {
            let comspec = std::env::var_os("ComSpec")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"));
            (comspec, vec!["/C".into(), script.into()])
        }
        #[cfg(not(windows))]
        {
            (PathBuf::from("/bin/sh"), vec!["-c".into(), script.into()])
        }
    }

    fn is_process_alive(pid: u32) -> bool {
        #[cfg(windows)]
        {
            use ::windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
            use ::windows::Win32::System::Threading::{
                GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            };
            // SAFETY: querying exit code of a process by PID.
            unsafe {
                let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                    return false;
                };
                let mut code = 0u32;
                let ok = GetExitCodeProcess(handle, &mut code).is_ok();
                let _ = CloseHandle(handle);
                ok && code == STILL_ACTIVE.0 as u32
            }
        }
        #[cfg(not(windows))]
        {
            // SAFETY: signal 0 probes existence only.
            unsafe { libc::kill(pid as i32, 0) == 0 }
        }
    }

    #[test]
    fn plain_session_args_preserve_no_tools_no_mcp_no_settings() {
        let claude = plain_session_args(CliApp::ClaudeCode, "sonnet", Some("s-1"), false);
        let joined: Vec<String> = claude
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(joined.contains(&"--strict-mcp-config".to_owned()));
        assert!(joined.contains(&"--tools".to_owned()));
        assert!(joined.contains(&"--setting-sources".to_owned()));
        assert!(joined.contains(&"--permission-prompts".to_owned()));
        assert!(joined.contains(&"--session-id".to_owned()));

        let agy = plain_session_args(CliApp::Antigravity, "gemini", Some("c-1"), true);
        let agy_joined: Vec<String> = agy
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(agy_joined.contains(&"--sandbox".to_owned()));
        assert!(agy_joined.contains(&"--conversation".to_owned()));
    }

    #[tokio::test]
    async fn crash_mid_turn_reconnects_and_caps_after_three_tries() {
        let dir = tempfile::tempdir().unwrap();
        let (prog, args) = shell_cmd("echo {\"partial\":true} && exit /b 1");
        #[cfg(not(windows))]
        let (prog, args) = shell_cmd("echo '{\"partial\":true}' && exit 1");

        let mut cfg = SessionConfig::new(CliApp::ClaudeCode, prog, dir.path().to_path_buf(), args);
        cfg.reconnect_backoff = vec![
            Duration::from_millis(5),
            Duration::from_millis(5),
            Duration::from_millis(5),
        ];
        let mut proc_ = SessionProcess::new(cfg);
        let err = proc_
            .send_turn(br#"{"msg":"hi"}"#, |_| TurnLineResult::Continue)
            .await
            .unwrap_err();
        assert_eq!(err, SessionFaultReason::ProcessExited);
        // Initial spawn + 3 bounded retries = 4 spawns total.
        assert_eq!(proc_.spawn_count(), 4);
    }

    #[tokio::test]
    async fn hang_stall_triggers_heartbeat_reconnect_and_fails_with_timed_out() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let (prog, args) = shell_cmd("ping -n 10 127.0.0.1 >nul");
        #[cfg(not(windows))]
        let (prog, args) = shell_cmd("sleep 10");

        let mut cfg = SessionConfig::new(CliApp::ClaudeCode, prog, dir.path().to_path_buf(), args);
        cfg.stall_timeout = Duration::from_millis(60);
        cfg.reconnect_backoff = vec![Duration::from_millis(5), Duration::from_millis(5)];
        let mut proc_ = SessionProcess::new(cfg);
        let err = proc_
            .send_turn(br#"{"msg":"hi"}"#, |_| TurnLineResult::Continue)
            .await
            .unwrap_err();
        assert_eq!(err, SessionFaultReason::TimedOut);
        assert_eq!(proc_.spawn_count(), 3);
    }

    #[tokio::test]
    async fn garbage_line_returns_protocol_error() {
        let dir = tempfile::tempdir().unwrap();
        let (prog, args) = shell_cmd("echo not-valid-json");
        let cfg = SessionConfig::new(CliApp::ClaudeCode, prog, dir.path().to_path_buf(), args);
        let mut proc_ = SessionProcess::new(cfg);
        let err = proc_
            .send_turn(br#"{"msg":"hi"}"#, |line| {
                if serde_json::from_str::<serde_json::Value>(line).is_ok() {
                    TurnLineResult::Complete(line.to_owned())
                } else {
                    TurnLineResult::ProtocolError
                }
            })
            .await
            .unwrap_err();
        assert_eq!(err, SessionFaultReason::ProtocolError);
    }

    #[tokio::test]
    async fn oversized_line_returns_protocol_error() {
        let dir = tempfile::tempdir().unwrap();
        let long_text = "x".repeat(120);
        let (prog, args) = shell_cmd(&format!("echo {long_text}"));
        let mut cfg = SessionConfig::new(CliApp::ClaudeCode, prog, dir.path().to_path_buf(), args);
        cfg.max_line_bytes = 64;
        let mut proc_ = SessionProcess::new(cfg);
        let err = proc_
            .send_turn(br#"{"msg":"hi"}"#, |_| TurnLineResult::Continue)
            .await
            .unwrap_err();
        assert_eq!(err, SessionFaultReason::ProtocolError);
    }

    #[tokio::test]
    async fn ignoring_stdin_close_is_killed_by_job_object_on_drop_and_cancel() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let (prog, args) = shell_cmd("ping -n 30 127.0.0.1 >nul");
        #[cfg(not(windows))]
        let (prog, args) = shell_cmd("sleep 30");

        // 1. Test cancel()
        let cfg = SessionConfig::new(
            CliApp::ClaudeCode,
            prog.clone(),
            dir.path().to_path_buf(),
            args.clone(),
        );
        let mut proc_ = SessionProcess::new(cfg);
        proc_.connect().unwrap();
        let pid = proc_.pid().expect("child pid");
        assert!(is_process_alive(pid));
        proc_.cancel();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!is_process_alive(pid), "child survived cancel()");

        // 2. Test Drop
        let cfg2 = SessionConfig::new(CliApp::ClaudeCode, prog, dir.path().to_path_buf(), args);
        let mut proc2 = SessionProcess::new(cfg2);
        proc2.connect().unwrap();
        let pid2 = proc2.pid().expect("child pid");
        assert!(is_process_alive(pid2));
        drop(proc2);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!is_process_alive(pid2), "child survived drop()");
    }

    #[tokio::test]
    async fn session_pool_caps_at_two_live_processes_per_profile_evicting_oldest_idle() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let (prog, args) = shell_cmd("ping -n 30 127.0.0.1 >nul");
        #[cfg(not(windows))]
        let (prog, args) = shell_cmd("sleep 30");

        let mut pool = SessionPool::default();
        let mut pids = Vec::new();
        for i in 1..=3 {
            let cfg = SessionConfig::new(
                CliApp::ClaudeCode,
                prog.clone(),
                dir.path().to_path_buf(),
                args.clone(),
            );
            let mut p = SessionProcess::new(cfg);
            p.connect().unwrap();
            pids.push(p.pid().unwrap());
            pool.insert("prof-1", format!("conv-{i}"), p);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(
            pool.len_for_profile("prof-1"),
            MAX_LIVE_SESSIONS_PER_PROFILE
        );
        // Oldest idle (conv-1) must have been evicted and killed.
        assert!(pool.get_mut("prof-1", "conv-1").is_none());
        assert!(pool.get_mut("prof-1", "conv-2").is_some());
        assert!(pool.get_mut("prof-1", "conv-3").is_some());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!is_process_alive(pids[0]), "evicted process still alive");

        pool.kill_all();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!is_process_alive(pids[1]));
        assert!(!is_process_alive(pids[2]));
    }
}
