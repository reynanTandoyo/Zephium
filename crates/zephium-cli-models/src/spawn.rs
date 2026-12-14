//! One bounded run of an app: an absolute program, an explicit environment,
//! no console window, stdin written then closed, stdout capped, a deadline,
//! and the whole process tree ended when the run is dropped or times out.

use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[cfg(windows)]
#[path = "spawn_windows.rs"]
mod windows;

const MAX_STDERR_BYTES: usize = 64 * 1024;
const MAX_ARGS: usize = 64;

/// The variables an app needs to find its own sign-in, settings and network,
/// copied from Zephium's environment when set. Nothing else is passed: API
/// keys in the environment would switch an app from the subscription to
/// billed API use.
#[cfg(windows)]
const INHERITED: &[&str] = &[
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "PATHEXT",
    "TEMP",
    "TMP",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERNAME",
    "USERDOMAIN",
    "COMPUTERNAME",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "CommonProgramFiles",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
    "ComSpec",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
];
#[cfg(not(windows))]
const INHERITED: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "TMPDIR",
    "LANG",
    "LC_ALL",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "all_proxy",
];

pub(crate) struct Run<'a> {
    /// Absolute.
    pub program: &'a Path,
    pub args: Vec<OsString>,
    /// A private folder the app may treat as its workspace.
    pub cwd: &'a Path,
    /// Written whole, then closed. `None` gives the app no stdin at all.
    pub stdin: Option<Vec<u8>>,
    pub timeout: Duration,
    pub max_stdout: usize,
    /// Fixed variables for this app, on top of [`INHERITED`].
    pub extra_env: &'a [(&'a str, &'a str)],
    /// Called with each complete output line while the app runs (T-596). The
    /// whole output is still collected and capped as without it. It runs on
    /// the reading task, so it must not block.
    pub on_line: Option<&'a OnLine<'a>>,
    /// Asked after each chunk of output has been reported to `on_line`: when
    /// it says true, the app and its whole process tree are ended at once and
    /// what was read so far is the output (T-935).
    pub stop_after: Option<&'a StopAfter<'a>>,
}

/// A question the reading task asks after each chunk of output.
pub(crate) type StopAfter<'a> = dyn Fn() -> bool + Send + Sync + 'a;

/// A function that is told about each complete output line.
pub(crate) type OnLine<'a> = dyn Fn(&str) + Send + Sync + 'a;

/// A line longer than this is dropped without being reported.
const MAX_LINE_BYTES: usize = 64 * 1024;
/// How much output is read at once.
const READ_CHUNK: usize = 8 * 1024;

/// Cuts a byte stream into lines for [`Run::on_line`], keeping at most one
/// partial line.
#[derive(Default)]
struct LineSplitter {
    pending: Vec<u8>,
    /// The current line already passed [`MAX_LINE_BYTES`]; its rest is skipped.
    overflow: bool,
}

impl LineSplitter {
    fn push(&mut self, chunk: &[u8], on_line: &OnLine<'_>) {
        let mut rest = chunk;
        while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
            self.append(&rest[..end]);
            self.emit(on_line);
            rest = &rest[end + 1..];
        }
        self.append(rest);
    }

    /// A last line without a newline is reported once at the end of the stream.
    fn finish(&mut self, on_line: &OnLine<'_>) {
        if !self.pending.is_empty() {
            self.emit(on_line);
        }
    }

    fn append(&mut self, bytes: &[u8]) {
        if self.overflow {
            return;
        }
        if self.pending.len() + bytes.len() > MAX_LINE_BYTES {
            self.overflow = true;
            self.pending.clear();
        } else {
            self.pending.extend_from_slice(bytes);
        }
    }

    fn emit(&mut self, on_line: &OnLine<'_>) {
        if std::mem::take(&mut self.overflow) {
            self.pending.clear();
            return;
        }
        let line = String::from_utf8_lossy(&self.pending);
        on_line(line.trim_end_matches('\r'));
        self.pending.clear();
    }
}

#[derive(Debug)]
pub(crate) struct Output {
    pub success: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SpawnError {
    /// The program could not be started or confined.
    Spawn,
    /// The run passed its deadline and was ended.
    Timeout,
    /// The app printed more than the run allows and was ended.
    TooLarge,
    /// Reading its output failed.
    Io,
}

/// The environment a run gets: the inherited allowlist, PATH with the
/// program's own folder first, and the app's fixed variables.
pub(crate) fn environment(program: &Path, extra: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = INHERITED
        .iter()
        .filter_map(|name| std::env::var_os(name).map(|value| (OsString::from(name), value)))
        .collect();
    let mut folders: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    folders.retain(|folder| folder.is_absolute());
    if let Some(folder) = program.parent() {
        folders.insert(0, folder.to_path_buf());
    }
    if let Ok(path) = std::env::join_paths(folders) {
        env.push(("PATH".into(), path));
    }
    env.push(("NO_COLOR".into(), "1".into()));
    env.extend(
        extra
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value))),
    );
    env
}

/// Ends the run's whole process tree when dropped.
pub(crate) struct Tree {
    pub(crate) child: tokio::process::Child,
    #[cfg(windows)]
    job: windows::Job,
    /// Cleared once the app is reaped, when its group id may be reused.
    #[cfg(unix)]
    group: Option<i32>,
}

impl Tree {
    /// Terminates the entire process tree immediately.
    pub(crate) fn stop(&mut self) {
        #[cfg(windows)]
        self.job.stop();
        #[cfg(unix)]
        if let Some(group) = self.group.take() {
            // SAFETY: a negative pid names only the process group this run
            // created for its own child.
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }
        let _ = self.child.start_kill();
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Long-lived child process whose entire process tree is terminated on drop or kill.
pub(crate) struct SpawnedSession {
    pub(crate) tree: Tree,
    pub(crate) stdin: tokio::process::ChildStdin,
    pub(crate) stdout: tokio::process::ChildStdout,
    pub(crate) stderr: tokio::process::ChildStderr,
}

fn spawn_tree(
    program: &Path,
    args: &[OsString],
    cwd: &Path,
    extra_env: &[(&str, &str)],
    piped_stdin: bool,
) -> Result<Tree, SpawnError> {
    if !program.is_absolute() || !cwd.is_absolute() || args.len() > MAX_ARGS {
        return Err(SpawnError::Spawn);
    }
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .env_clear()
        .envs(environment(program, extra_env))
        .current_dir(cwd)
        .stdin(if piped_stdin {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // No console window; suspended until the job admits the whole tree.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000 | 0x0000_0004);
    #[cfg(windows)]
    let job = windows::Job::new().map_err(|()| SpawnError::Spawn)?;
    #[cfg(unix)]
    command.process_group(0);
    let child = command.spawn().map_err(|_| SpawnError::Spawn)?;
    #[cfg(windows)]
    let tree = {
        let assigned = job.assign_and_resume(&child);
        let tree = Tree { child, job };
        assigned.map_err(|()| SpawnError::Spawn)?;
        tree
    };
    #[cfg(unix)]
    let tree = {
        let group = child.id().and_then(|id| i32::try_from(id).ok());
        Tree { child, group }
    };
    #[cfg(not(any(windows, unix)))]
    let tree = Tree { child };
    Ok(tree)
}

pub(crate) fn spawn_session(
    program: &Path,
    args: &[OsString],
    cwd: &Path,
    extra_env: &[(&str, &str)],
) -> Result<SpawnedSession, SpawnError> {
    let mut tree = spawn_tree(program, args, cwd, extra_env, true)?;
    let stdin = tree.child.stdin.take().ok_or(SpawnError::Spawn)?;
    let stdout = tree.child.stdout.take().ok_or(SpawnError::Spawn)?;
    let stderr = tree.child.stderr.take().ok_or(SpawnError::Spawn)?;
    Ok(SpawnedSession {
        tree,
        stdin,
        stdout,
        stderr,
    })
}

pub(crate) async fn run(run: Run<'_>) -> Result<Output, SpawnError> {
    let mut tree = spawn_tree(
        run.program,
        &run.args,
        run.cwd,
        run.extra_env,
        run.stdin.is_some(),
    )?;
    let stdin = tree.child.stdin.take();
    let mut stdout = tree.child.stdout.take().ok_or(SpawnError::Spawn)?;
    let mut stderr = tree.child.stderr.take().ok_or(SpawnError::Spawn)?;
    let max_stdout = run.max_stdout;
    let on_line = run.on_line;
    let stop_after = run.stop_after;
    let input = run.stdin;
    let work = async {
        let write = async {
            if let (Some(mut pipe), Some(bytes)) = (stdin, input) {
                // An app that exits without reading its input is not an error here.
                let _ = pipe.write_all(&bytes).await;
                let _ = pipe.shutdown().await;
            }
            Ok::<(), SpawnError>(())
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut stdout = (&mut stdout).take(max_stdout as u64 + 1);
        let mut stderr = (&mut stderr).take(MAX_STDERR_BYTES as u64);
        let stop_now = tokio::sync::Notify::new();
        // Too much output ends the run at once, without waiting for stderr.
        let read_out = async {
            let mut lines = LineSplitter::default();
            let mut chunk = [0u8; READ_CHUNK];
            loop {
                let read = stdout.read(&mut chunk).await.map_err(|_| SpawnError::Io)?;
                if read == 0 {
                    break;
                }
                out.extend_from_slice(&chunk[..read]);
                if let Some(on_line) = on_line {
                    lines.push(&chunk[..read], on_line);
                }
                if stop_after.is_some_and(|stop| stop()) {
                    stop_now.notify_one();
                    return Ok(());
                }
            }
            if let Some(on_line) = on_line {
                lines.finish(on_line);
            }
            if out.len() > max_stdout {
                return Err(SpawnError::TooLarge);
            }
            Ok(())
        };
        // Stderr past its cap is drained, so a chatty app never blocks on it.
        let read_err = async {
            stderr
                .read_to_end(&mut err)
                .await
                .map_err(|_| SpawnError::Io)?;
            tokio::io::copy(stderr.get_mut(), &mut tokio::io::sink())
                .await
                .map(drop)
                .map_err(|_| SpawnError::Io)
        };
        // The futures borrow the buffers and end with this block, so a stop
        // can end the app and still hand back what was read.
        let stopped = {
            let join = async { tokio::try_join!(write, read_out, read_err) };
            tokio::select! {
                joined = join => {
                    joined?;
                    false
                }
                () = stop_now.notified() => true,
            }
        };
        if stopped {
            tree.stop();
        }
        let status = tree.child.wait().await.map_err(|_| SpawnError::Io)?;
        #[cfg(unix)]
        {
            tree.group = None;
        }
        Ok(Output {
            success: status.success(),
            stdout: out,
            stderr: err,
        })
    };
    let result = tokio::time::timeout(run.timeout, work)
        .await
        .map_err(|_| SpawnError::Timeout)?;
    drop(tree);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A shell that runs `windows` (PowerShell) or `unix` (sh) as a script.
    fn shell(windows: &str, unix: &str) -> (std::path::PathBuf, Vec<OsString>) {
        if cfg!(windows) {
            let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
            let program = Path::new(&root)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe");
            let args = ["-NoProfile", "-NonInteractive", "-Command", windows];
            (program, args.iter().map(Into::into).collect())
        } else {
            (
                std::path::PathBuf::from("/bin/sh"),
                ["-c", unix].iter().map(Into::into).collect(),
            )
        }
    }

    async fn run_script(
        windows: &str,
        unix: &str,
        max_stdout: usize,
        on_line: Option<&OnLine<'_>>,
    ) -> Result<Output, SpawnError> {
        let (program, args) = shell(windows, unix);
        let cwd = std::env::temp_dir();
        run(Run {
            program: &program,
            args,
            cwd: &cwd,
            stdin: None,
            timeout: Duration::from_secs(60),
            max_stdout,
            extra_env: &[],
            on_line,
            stop_after: None,
        })
        .await
    }

    /// Windows PowerShell and sh spellings of "print `text`, flush, pause".
    fn write_ps(text: &str, pause_ms: u32) -> String {
        format!(
            "[Console]::Out.Write(\"{text}\"); [Console]::Out.Flush(); Start-Sleep -Milliseconds {pause_ms}; "
        )
    }

    #[test]
    fn splitter_reports_complete_lines_trims_cr_and_keeps_a_tail() {
        let seen = Mutex::new(Vec::new());
        let record = |line: &str| seen.lock().unwrap().push(line.to_owned());
        let mut lines = LineSplitter::default();
        lines.push(b"one\r\ntw", &record);
        lines.push(b"o\n\nthree", &record);
        assert_eq!(*seen.lock().unwrap(), ["one", "two", ""]);
        lines.finish(&record);
        assert_eq!(*seen.lock().unwrap(), ["one", "two", "", "three"]);
        // Nothing pending: finish says nothing more.
        lines.finish(&record);
        assert_eq!(seen.lock().unwrap().len(), 4);
    }

    #[test]
    fn splitter_joins_a_line_split_across_chunks_once() {
        let seen = Mutex::new(Vec::new());
        let record = |line: &str| seen.lock().unwrap().push(line.to_owned());
        let mut lines = LineSplitter::default();
        for part in [&b"he"[..], b"l", b"lo wor", b"ld\n"] {
            lines.push(part, &record);
        }
        assert_eq!(*seen.lock().unwrap(), ["hello world"]);
    }

    #[test]
    fn splitter_drops_a_line_over_64_kib_and_keeps_later_lines() {
        let seen = Mutex::new(Vec::new());
        let record = |line: &str| seen.lock().unwrap().push(line.to_owned());
        let mut lines = LineSplitter::default();
        let long = vec![b'a'; 70 * 1024];
        // The long line arrives in 8 KiB chunks, as from a pipe.
        for chunk in long.chunks(READ_CHUNK) {
            lines.push(chunk, &record);
        }
        lines.push(b"\nafter\n", &record);
        assert_eq!(*seen.lock().unwrap(), ["after"]);
        // A line of exactly 64 KiB is still delivered.
        let exact = vec![b'b'; MAX_LINE_BYTES];
        lines.push(&exact, &record);
        lines.push(b"\n", &record);
        assert_eq!(seen.lock().unwrap().len(), 2);
        // An over-long last line with no newline is dropped at the end too.
        lines.push(&vec![b'c'; MAX_LINE_BYTES + 1], &record);
        lines.finish(&record);
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn splitter_is_lossy_for_invalid_utf8() {
        let seen = Mutex::new(Vec::new());
        let record = |line: &str| seen.lock().unwrap().push(line.to_owned());
        let mut lines = LineSplitter::default();
        lines.push(b"ok \xff\xfe\n", &record);
        assert_eq!(seen.lock().unwrap()[0], "ok \u{fffd}\u{fffd}");
    }

    #[tokio::test]
    async fn lines_arrive_in_order_while_the_child_runs() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let started = std::time::Instant::now();
        let stamps = std::sync::Arc::new(Mutex::new(Vec::new()));
        let times = stamps.clone();
        let record = move |line: &str| {
            sink.lock().unwrap().push(line.to_owned());
            times.lock().unwrap().push(started.elapsed());
        };
        let ps = format!(
            "{}{}{}",
            write_ps("one`n", 700),
            write_ps("two`n", 700),
            write_ps("three`n", 0)
        );
        let sh = "printf 'one\\n'; sleep 0.7; printf 'two\\n'; sleep 0.7; printf 'three\\n'";
        let output = run_script(&ps, sh, 4096, Some(&record)).await.unwrap();
        assert!(output.success);
        assert_eq!(*seen.lock().unwrap(), ["one", "two", "three"]);
        // The first line arrived well before the child ended.
        let stamps = stamps.lock().unwrap();
        assert!(
            stamps[2] > stamps[0] + Duration::from_millis(500),
            "lines were reported while the child ran: {stamps:?}"
        );
    }

    #[tokio::test]
    async fn a_stop_ends_the_app_and_keeps_the_output_so_far() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let record = move |line: &str| sink.lock().unwrap().push(line.to_owned());
        let looked = seen.clone();
        let stop = move || looked.lock().unwrap().iter().any(|line| line == "two");
        let ps = format!(
            "{}{}{}",
            write_ps("one`n", 0),
            write_ps("two`n", 0),
            "Start-Sleep -Seconds 30; [Console]::Out.Write(\"three`n\")"
        );
        let sh = "printf 'one\\n'; printf 'two\\n'; sleep 30; printf 'three\\n'";
        let (program, args) = shell(&ps, sh);
        let cwd = std::env::temp_dir();
        let started = std::time::Instant::now();
        let output = run(Run {
            program: &program,
            args,
            cwd: &cwd,
            stdin: None,
            timeout: Duration::from_secs(60),
            max_stdout: 4096,
            extra_env: &[],
            on_line: Some(&record),
            stop_after: Some(&stop),
        })
        .await
        .unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the app was ended"
        );
        assert_eq!(output.stdout, b"one\ntwo\n");
        assert_eq!(*seen.lock().unwrap(), ["one", "two"]);
    }

    #[tokio::test]
    async fn collected_output_is_the_same_with_and_without_on_line() {
        let ps = format!("{}{}", write_ps("alpha`nbeta`n", 0), write_ps("gam", 0));
        let sh = "printf 'alpha\\nbeta\\ngam'";
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let record = move |line: &str| sink.lock().unwrap().push(line.to_owned());
        let with = run_script(&ps, sh, 4096, Some(&record)).await.unwrap();
        let without = run_script(&ps, sh, 4096, None).await.unwrap();
        assert_eq!(with.stdout, without.stdout);
        assert_eq!(with.stdout, b"alpha\nbeta\ngam");
        // The last partial line is reported once at the end of the stream.
        assert_eq!(*seen.lock().unwrap(), ["alpha", "beta", "gam"]);
    }

    #[tokio::test]
    async fn a_line_split_across_two_writes_arrives_once() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let record = move |line: &str| sink.lock().unwrap().push(line.to_owned());
        let ps = format!("{}{}", write_ps("hel", 500), write_ps("lo`n", 0));
        let sh = "printf 'hel'; sleep 0.5; printf 'lo\\n'";
        run_script(&ps, sh, 4096, Some(&record)).await.unwrap();
        assert_eq!(*seen.lock().unwrap(), ["hello"]);
    }

    #[tokio::test]
    async fn a_70_kib_line_is_not_delivered_and_later_lines_still_are() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let record = move |line: &str| sink.lock().unwrap().push(line.to_owned());
        let ps = "[Console]::Out.Write(('a' * 71680) + \"`n\"); [Console]::Out.Write(\"after`n\")";
        let sh = "head -c 71680 /dev/zero | tr '\\0' a; printf '\\nafter\\n'";
        let output = run_script(ps, sh, 200 * 1024, Some(&record)).await.unwrap();
        assert_eq!(*seen.lock().unwrap(), ["after"]);
        // The collected output still holds everything.
        assert!(output.stdout.len() > 70 * 1024);
    }

    #[tokio::test]
    async fn output_past_max_stdout_still_ends_the_run_with_too_large() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let record = move |line: &str| sink.lock().unwrap().push(line.to_owned());
        let ps = "1..50 | ForEach-Object { 'x' * 100 }";
        let sh = "i=0; while [ $i -lt 50 ]; do printf '%0100d\\n' 0; i=$((i+1)); done";
        let with = run_script(ps, sh, 1000, Some(&record)).await;
        assert_eq!(with.unwrap_err(), SpawnError::TooLarge);
        let without = run_script(ps, sh, 1000, None).await;
        assert_eq!(without.unwrap_err(), SpawnError::TooLarge);
    }

    #[test]
    fn environment_is_an_allowlist_with_the_program_folder_first() {
        let program = if cfg!(windows) {
            Path::new(r"C:\apps\claude\claude.exe")
        } else {
            Path::new("/opt/apps/claude")
        };
        let env = environment(program, &[("APP_FIXED", "1")]);
        let names: Vec<String> = env
            .iter()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        for name in &names {
            assert!(
                INHERITED.contains(&name.as_str())
                    || ["PATH", "NO_COLOR", "APP_FIXED"].contains(&name.as_str()),
                "{name}"
            );
        }
        for secret in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY"] {
            assert!(!names.iter().any(|name| name == secret));
        }
        let path = &env.iter().find(|(name, _)| name == "PATH").unwrap().1;
        let first = std::env::split_paths(path).next().unwrap();
        assert_eq!(first, program.parent().unwrap());
    }
}
