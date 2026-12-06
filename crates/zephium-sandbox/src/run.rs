//! `Sandbox`: one call that checks a script, finds Python, prepares the
//! private runtime, runs the script confined and returns bounded text and
//! the files it left behind (T-590).
//!
//! Every refusal happens before anything is written: a bad session id, an
//! empty or oversized script, no confining runner, a busy chat or no free
//! slot, and no Python on this computer. A chat's scratch folder stays after
//! a run (a data-crunching chat reuses its files) until the chat is
//! forgotten.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tokio::sync::Semaphore;

use crate::python::{self, Install};
use crate::scratch::{valid_session, Scratch};
use crate::{Confiner, Limits, RunOutput, SandboxError, Spec, Status};

/// Runs allowed at once in the whole app.
const GLOBAL_SLOTS: usize = 2;
/// After `forget_session` a run for that chat is refused for this long.
const FORGET_WINDOW: Duration = Duration::from_secs(1);
/// How long `forget_session` waits for a running run of that chat.
const FORGET_WAIT: Duration = Duration::from_secs(2);
/// The fixed interpreter arguments: isolated, no site, no bytecode, UTF-8.
const PYTHON_ARGS: [&str; 6] = ["-I", "-S", "-B", "-X", "utf8", "main.py"];

#[derive(Default)]
struct State {
    /// Sessions with a run in progress.
    busy: HashSet<String>,
    /// Sessions being forgotten, and since when.
    leaving: HashMap<String, Instant>,
}

/// The sandbox of the whole app.
pub struct Sandbox {
    root: PathBuf,
    confiner: Arc<dyn Confiner>,
    state: Mutex<State>,
    slots: Semaphore,
    /// Tests fix the lookup result (`Some(None)`: no Python), so no real
    /// Python is looked for.
    #[cfg(test)]
    install: Option<Option<Install>>,
}

/// Releases a session's busy mark, also on error or cancellation. The global
/// slot is released by its own permit.
struct Guard<'a> {
    sandbox: &'a Sandbox,
    session: String,
    _permit: tokio::sync::SemaphorePermit<'a>,
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.sandbox.state().busy.remove(&self.session);
    }
}

impl Sandbox {
    /// A sandbox keeping its folders under `root`. On Windows runs are
    /// confined by [`crate::WindowsConfiner`]; elsewhere every run is refused
    /// as [`SandboxError::Unavailable`].
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        #[cfg(windows)]
        let confiner: Arc<dyn Confiner> = Arc::new(crate::windows::WindowsConfiner);
        #[cfg(not(windows))]
        let confiner: Arc<dyn Confiner> = Arc::new(crate::Unsupported);
        Self::with_confiner(root, confiner)
    }

    pub(crate) fn with_confiner(root: PathBuf, confiner: Arc<dyn Confiner>) -> Self {
        Self {
            root,
            confiner,
            state: Mutex::new(State::default()),
            slots: Semaphore::new(GLOBAL_SLOTS),
            #[cfg(test)]
            install: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_install(mut self, install: Option<Install>) -> Self {
        self.install = Some(install);
        self
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn scratch(&self) -> Scratch {
        Scratch::new(self.root.clone())
    }

    fn find_python(&self) -> Option<Install> {
        #[cfg(test)]
        if let Some(fixed) = &self.install {
            return fixed.clone();
        }
        python::find()
    }

    /// Whether the sandbox can run here. Finds Python by reading records; it
    /// never runs it.
    #[must_use]
    pub fn status(&self) -> Status {
        if !self.confiner.available() {
            return Status::Unavailable;
        }
        match self.find_python() {
            Some(install) => Status::Available {
                version: format!("{}.{}", install.version.0, install.version.1),
            },
            None => Status::PythonNotFound,
        }
    }

    /// Runs `script` for the chat `session`, confined, and returns its bounded
    /// output and the files it left in the chat's work folder.
    ///
    /// # Errors
    ///
    /// A closed [`SandboxError`]; nothing is written for a refusal that comes
    /// before the run.
    pub async fn run_python(
        &self,
        session: &str,
        script: &str,
        limits: Limits,
    ) -> Result<RunOutput, SandboxError> {
        let limits = limits.checked();
        if !valid_session(session) {
            return Err(SandboxError::BadSession);
        }
        if script.is_empty() || script.len() > limits.max_script_bytes {
            return Err(SandboxError::ScriptTooLarge);
        }
        if !self.confiner.available() {
            return Err(SandboxError::Unavailable);
        }
        let guard = self.enter(session)?;
        let install = self.find_python().ok_or(SandboxError::PythonNotFound)?;
        let prepared = {
            let root = self.root.clone();
            let session = session.to_owned();
            let script = script.to_owned();
            tokio::task::spawn_blocking(move || prepare(&root, &install, &session, &script))
                .await
                .map_err(|_| SandboxError::Io)??
        };
        let spec = Spec {
            program: prepared.runtime_exe,
            args: PYTHON_ARGS.iter().map(OsString::from).collect(),
            work: prepared.work,
            tmp: prepared.tmp,
            runtime: Some(prepared.runtime_dir),
            limits,
        };
        let raw = self.confiner.run(spec).await?;
        let scratch = self.scratch();
        let (artifacts, artifacts_cut) = scratch.artifacts(session, &limits);
        drop(guard);
        let (stdout, out_cut) = clean(&raw.stdout, limits.max_stdout);
        let (stderr, err_cut) = clean(&raw.stderr, limits.max_stderr);
        Ok(RunOutput {
            exit_code: raw.exit_code,
            stdout,
            stderr,
            truncated: raw.stdout_cut || out_cut || err_cut || artifacts_cut,
            timed_out: raw.timed_out,
            artifacts,
        })
    }

    /// Marks the session busy and takes a global slot: never queues.
    fn enter(&self, session: &str) -> Result<Guard<'_>, SandboxError> {
        let mut state = self.state();
        state
            .leaving
            .retain(|_, since| since.elapsed() < FORGET_WINDOW);
        if state.leaving.contains_key(session) {
            return Err(SandboxError::BadSession);
        }
        if state.busy.contains(session) {
            return Err(SandboxError::Busy);
        }
        let permit = self.slots.try_acquire().map_err(|_| SandboxError::Busy)?;
        state.busy.insert(session.to_owned());
        Ok(Guard {
            sandbox: self,
            session: session.to_owned(),
            _permit: permit,
        })
    }

    /// Deletes everything of a chat. Refuses new runs of it for a second and
    /// waits up to two seconds for a running one to end. True when the
    /// folder is gone.
    pub fn forget_session(&self, session: &str) -> bool {
        if !valid_session(session) {
            return false;
        }
        {
            let mut state = self.state();
            state
                .leaving
                .retain(|_, since| since.elapsed() < FORGET_WINDOW);
            state.leaving.insert(session.to_owned(), Instant::now());
        }
        let started = Instant::now();
        while self.state().busy.contains(session) && started.elapsed() < FORGET_WAIT {
            std::thread::sleep(Duration::from_millis(20));
        }
        if self.state().busy.contains(session) {
            // Still running: its files are in use, nothing is deleted now.
            return false;
        }
        self.scratch().forget(session)
    }

    /// Removes the folder of every chat not in `keep` (and any folder that is
    /// not a chat's); a chat with a run in progress is never touched.
    pub fn sweep_orphans(&self, keep: &[String]) -> usize {
        let mut keep: Vec<String> = keep.to_vec();
        keep.extend(self.state().busy.iter().cloned());
        self.scratch().sweep(&keep)
    }
}

struct Prepared {
    runtime_exe: PathBuf,
    runtime_dir: PathBuf,
    work: PathBuf,
    tmp: PathBuf,
}

/// The blocking part: runtime copy, scratch folders, the script file.
fn prepare(
    root: &std::path::Path,
    install: &Install,
    session: &str,
    script: &str,
) -> Result<Prepared, SandboxError> {
    let runtime = python::prepare_runtime(install, &root.join("runtime"))?;
    let (work, tmp) = Scratch::new(root.to_path_buf()).prepare(session)?;
    std::fs::write(work.join("main.py"), script.as_bytes()).map_err(|_| SandboxError::Io)?;
    Ok(Prepared {
        runtime_exe: runtime.exe,
        runtime_dir: runtime.dir,
        work,
        tmp,
    })
}

/// Lossy UTF-8 without control characters other than newline and tab, cut at
/// `cap` bytes on a character boundary. The flag is true when it was cut.
fn clean(bytes: &[u8], cap: usize) -> (String, bool) {
    let text: String = String::from_utf8_lossy(bytes)
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    if text.len() <= cap {
        return (text, false);
    }
    let mut end = cap;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_owned(), true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::future::Future;
    use std::path::Path;
    use std::pin::Pin;

    use crate::{Raw, Unsupported};

    /// A confiner that records each `Spec` and answers a scripted `Raw`; with
    /// `hold` set it waits for a release first, so runs can overlap.
    struct Fake {
        specs: Mutex<Vec<Spec>>,
        answer: Mutex<Result<Raw, SandboxError>>,
        hold: Option<Arc<tokio::sync::Notify>>,
        started: Arc<tokio::sync::Notify>,
        write_files: Mutex<Vec<(String, Vec<u8>)>>,
    }

    impl Fake {
        fn new(answer: Result<Raw, SandboxError>) -> Arc<Self> {
            Arc::new(Self {
                specs: Mutex::new(Vec::new()),
                answer: Mutex::new(answer),
                hold: None,
                started: Arc::new(tokio::sync::Notify::new()),
                write_files: Mutex::new(Vec::new()),
            })
        }

        fn holding(answer: Result<Raw, SandboxError>) -> Arc<Self> {
            Arc::new(Self {
                specs: Mutex::new(Vec::new()),
                answer: Mutex::new(answer),
                hold: Some(Arc::new(tokio::sync::Notify::new())),
                started: Arc::new(tokio::sync::Notify::new()),
                write_files: Mutex::new(Vec::new()),
            })
        }
    }

    impl Confiner for Fake {
        fn run<'a>(
            &'a self,
            spec: Spec,
        ) -> Pin<Box<dyn Future<Output = Result<Raw, SandboxError>> + Send + 'a>> {
            Box::pin(async move {
                for (name, bytes) in self.write_files.lock().expect("files").iter() {
                    fs::write(spec.work.join(name), bytes).expect("script output file");
                }
                self.specs.lock().expect("specs").push(spec);
                self.started.notify_one();
                if let Some(hold) = &self.hold {
                    hold.notified().await;
                }
                self.answer.lock().expect("answer").clone()
            })
        }
    }

    fn ok_raw() -> Raw {
        Raw {
            exit_code: Some(0),
            stdout: b"hi\n".to_vec(),
            stderr: Vec::new(),
            timed_out: false,
            stdout_cut: false,
        }
    }

    /// A tempdir holding a fake install (right file names, nothing runnable).
    fn fake_install(base: &Path) -> Install {
        let root = base.join("py");
        fs::create_dir_all(root.join("Lib")).expect("lib");
        fs::write(root.join("python.exe"), vec![b'M'; 10 * 1024]).expect("exe");
        fs::write(root.join("python313.dll"), b"dll").expect("dll");
        fs::write(root.join("Lib").join("os.py"), b"# os").expect("os");
        Install {
            exe: root.join("python.exe"),
            root,
            version: (3, 13),
        }
    }

    struct Rig {
        dir: tempfile::TempDir,
        fake: Arc<Fake>,
        sandbox: Arc<Sandbox>,
    }

    fn rig(fake: Arc<Fake>) -> Rig {
        let dir = tempfile::tempdir().expect("tempdir");
        let install = fake_install(dir.path());
        let sandbox = Arc::new(
            Sandbox::with_confiner(dir.path().join("sandbox"), fake.clone())
                .with_install(Some(install)),
        );
        Rig { dir, fake, sandbox }
    }

    fn session_dir(rig: &Rig, id: &str) -> PathBuf {
        rig.dir.path().join("sandbox").join("sessions").join(id)
    }

    #[tokio::test]
    async fn the_spec_is_fixed_and_uses_the_private_runtime_copy() {
        let r = rig(Fake::new(Ok(ok_raw())));
        let out = r
            .sandbox
            .run_python("chat-1", "print('hi')", Limits::default())
            .await
            .expect("run");
        assert_eq!(out.stdout, "hi\n");
        assert_eq!(out.exit_code, Some(0));
        let specs = r.fake.specs.lock().expect("specs");
        let spec = &specs[0];
        let args: Vec<_> = spec.args.iter().map(|a| a.to_string_lossy()).collect();
        assert_eq!(args, ["-I", "-S", "-B", "-X", "utf8", "main.py"]);
        let runtime = r.dir.path().join("sandbox").join("runtime");
        assert!(spec.program.starts_with(&runtime), "{:?}", spec.program);
        assert!(!spec.program.starts_with(r.dir.path().join("py")));
        assert_eq!(spec.runtime.as_deref(), spec.program.parent());
        assert_eq!(
            fs::read_to_string(spec.work.join("main.py")).expect("script"),
            "print('hi')"
        );
        assert_eq!(spec.limits, Limits::default());
    }

    #[tokio::test]
    async fn a_new_script_replaces_the_old_one() {
        let r = rig(Fake::new(Ok(ok_raw())));
        r.sandbox
            .run_python("chat-1", "first", Limits::default())
            .await
            .expect("first");
        r.sandbox
            .run_python("chat-1", "second", Limits::default())
            .await
            .expect("second");
        let main = session_dir(&r, "chat-1").join("work").join("main.py");
        assert_eq!(fs::read_to_string(main).expect("script"), "second");
    }

    #[tokio::test]
    async fn bad_scripts_and_sessions_are_refused_before_anything_is_written() {
        let r = rig(Fake::new(Ok(ok_raw())));
        let big = "x".repeat(Limits::default().max_script_bytes + 1);
        assert_eq!(
            r.sandbox
                .run_python("chat-1", &big, Limits::default())
                .await
                .unwrap_err(),
            SandboxError::ScriptTooLarge
        );
        assert_eq!(
            r.sandbox
                .run_python("chat-1", "", Limits::default())
                .await
                .unwrap_err(),
            SandboxError::ScriptTooLarge
        );
        for bad in ["", "../x", "a/b", "a b", &"a".repeat(41)] {
            assert_eq!(
                r.sandbox
                    .run_python(bad, "print(1)", Limits::default())
                    .await
                    .unwrap_err(),
                SandboxError::BadSession,
                "{bad:?}"
            );
        }
        assert!(
            !r.dir.path().join("sandbox").exists(),
            "nothing is written for a refusal"
        );
        assert!(r.fake.specs.lock().expect("specs").is_empty());
        // Exactly the limit is accepted.
        let exact = "x".repeat(Limits::default().max_script_bytes);
        r.sandbox
            .run_python("chat-1", &exact, Limits::default())
            .await
            .expect("exact size");
    }

    #[tokio::test]
    async fn limits_cannot_be_raised_past_the_defaults() {
        let r = rig(Fake::new(Ok(ok_raw())));
        let greedy = Limits {
            wall: Duration::from_secs(600),
            memory_bytes: u64::MAX,
            cpu_seconds: u64::MAX,
            max_stdout: usize::MAX,
            max_stderr: usize::MAX,
            max_artifacts: 1000,
            max_artifact_bytes: usize::MAX,
            max_script_bytes: usize::MAX,
        };
        r.sandbox
            .run_python("chat-1", "print(1)", greedy)
            .await
            .expect("run");
        let spec = r.fake.specs.lock().expect("specs")[0].clone();
        assert_eq!(spec.limits.wall, Duration::from_secs(30));
        assert_eq!(spec.limits.memory_bytes, Limits::default().memory_bytes);
        assert_eq!(spec.limits.max_stdout, Limits::default().max_stdout);
        // A script over the default size is still refused with greedy limits.
        let big = "x".repeat(Limits::default().max_script_bytes + 1);
        assert_eq!(
            r.sandbox
                .run_python("chat-1", &big, greedy)
                .await
                .unwrap_err(),
            SandboxError::ScriptTooLarge
        );
    }

    #[tokio::test]
    async fn a_second_run_of_one_chat_is_busy_and_a_third_global_run_is_busy() {
        let r = rig(Fake::holding(Ok(ok_raw())));
        let hold = r.fake.hold.clone().expect("hold");
        let started = r.fake.started.clone();
        let a = {
            let s = r.sandbox.clone();
            tokio::spawn(async move { s.run_python("chat-a", "1", Limits::default()).await })
        };
        started.notified().await;
        // Same chat: Busy, and nothing about the first run is disturbed.
        assert_eq!(
            r.sandbox
                .run_python("chat-a", "2", Limits::default())
                .await
                .unwrap_err(),
            SandboxError::Busy
        );
        let b = {
            let s = r.sandbox.clone();
            tokio::spawn(async move { s.run_python("chat-b", "1", Limits::default()).await })
        };
        started.notified().await;
        // Two runs are active: a third chat gets no slot and does not queue.
        assert_eq!(
            r.sandbox
                .run_python("chat-c", "1", Limits::default())
                .await
                .unwrap_err(),
            SandboxError::Busy
        );
        assert!(!session_dir(&r, "chat-c").exists());
        hold.notify_waiters();
        a.await.expect("join").expect("a");
        b.await.expect("join").expect("b");
        // Everything is released: chat-c runs now.
        let c = {
            let s = r.sandbox.clone();
            tokio::spawn(async move { s.run_python("chat-c", "1", Limits::default()).await })
        };
        started.notified().await;
        hold.notify_waiters();
        c.await.expect("join").expect("c");
    }

    #[tokio::test]
    async fn the_guard_releases_after_an_error() {
        let r = rig(Fake::new(Err(SandboxError::Launch)));
        for _ in 0..3 {
            assert_eq!(
                r.sandbox
                    .run_python("chat-1", "1", Limits::default())
                    .await
                    .unwrap_err(),
                SandboxError::Launch,
                "the chat is never stuck busy"
            );
        }
        // Three runs on two global slots also prove the slot comes back.
        assert!(r.sandbox.state().busy.is_empty());
    }

    #[tokio::test]
    async fn the_guard_releases_when_the_run_is_cancelled() {
        let r = rig(Fake::holding(Ok(ok_raw())));
        let started = r.fake.started.clone();
        let task = {
            let s = r.sandbox.clone();
            tokio::spawn(async move { s.run_python("chat-1", "1", Limits::default()).await })
        };
        started.notified().await;
        task.abort();
        let _ = task.await;
        assert!(r.sandbox.state().busy.is_empty());
        assert_eq!(r.sandbox.slots.available_permits(), GLOBAL_SLOTS);
    }

    #[tokio::test]
    async fn stdout_is_cut_at_the_cap_and_control_characters_are_removed() {
        let mut raw = ok_raw();
        raw.stdout = format!("a\u{1b}[31mb\u{7}\r\n\tc{}", "x".repeat(40_000)).into_bytes();
        raw.stderr = b"err\x00or\x0b!\n".to_vec();
        let r = rig(Fake::new(Ok(raw)));
        let out = r
            .sandbox
            .run_python("chat-1", "1", Limits::default())
            .await
            .expect("run");
        assert!(out.stdout.len() <= Limits::default().max_stdout);
        assert!(out.truncated);
        assert!(
            out.stdout.starts_with("a[31mb\n\tc"),
            "{:?}",
            &out.stdout[..12]
        );
        assert!(!out.stdout.contains('\u{1b}') && !out.stdout.contains('\r'));
        assert_eq!(out.stderr, "error!\n");
    }

    #[test]
    fn clean_cuts_on_a_character_boundary_and_keeps_newline_and_tab() {
        let (text, cut) = clean("a\tb\nc".as_bytes(), 100);
        assert_eq!((text.as_str(), cut), ("a\tb\nc", false));
        // Three-byte characters: a cap in the middle of one drops it whole.
        let (text, cut) = clean("\u{2603}\u{2603}".as_bytes(), 4);
        assert_eq!((text.as_str(), cut), ("\u{2603}", true));
        let (text, cut) = clean(b"\xff\xfeok", 10);
        assert_eq!(text, "\u{fffd}\u{fffd}ok");
        assert!(!cut);
        let (text, cut) = clean(b"", 0);
        assert_eq!((text.as_str(), cut), ("", false));
    }

    #[tokio::test]
    async fn a_cut_from_the_runner_and_the_timeout_flag_pass_through() {
        let mut raw = ok_raw();
        raw.stdout_cut = true;
        raw.timed_out = true;
        raw.exit_code = None;
        let r = rig(Fake::new(Ok(raw)));
        let out = r
            .sandbox
            .run_python("chat-1", "1", Limits::default())
            .await
            .expect("run");
        assert!(out.truncated && out.timed_out);
        assert_eq!(out.exit_code, None);
    }

    #[tokio::test]
    async fn artifacts_come_back_and_a_file_over_one_mib_does_not() {
        let fake = Fake::new(Ok(ok_raw()));
        {
            let mut files = fake.write_files.lock().expect("files");
            files.push(("result.csv".to_owned(), b"a,b\n1,2\n".to_vec()));
            files.push(("huge.bin".to_owned(), vec![0u8; 1024 * 1024 + 1]));
            files.push((".hidden".to_owned(), b"h".to_vec()));
        }
        let r = rig(fake);
        let out = r
            .sandbox
            .run_python("chat-1", "1", Limits::default())
            .await
            .expect("run");
        let names: Vec<_> = out.artifacts.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["result.csv"]);
        assert_eq!(out.artifacts[0].bytes, b"a,b\n1,2\n");
        assert!(out.truncated, "the skipped big file is reported");
    }

    #[tokio::test]
    async fn the_scratch_stays_after_a_run_and_is_gone_after_forget() {
        let fake = Fake::new(Ok(ok_raw()));
        fake.write_files
            .lock()
            .expect("files")
            .push(("keep.txt".to_owned(), b"k".to_vec()));
        let r = rig(fake);
        r.sandbox
            .run_python("chat-1", "1", Limits::default())
            .await
            .expect("run");
        let dir = session_dir(&r, "chat-1");
        assert!(
            dir.join("work").join("keep.txt").exists(),
            "kept after the run"
        );
        assert!(dir.join("tmp").is_dir());
        assert!(r.sandbox.forget_session("chat-1"));
        assert!(!dir.exists());
        assert!(r.sandbox.forget_session("chat-1"), "false-safe twice");
        assert!(
            !r.sandbox.forget_session("../chat-1"),
            "a bad id removes nothing"
        );
    }

    #[tokio::test]
    async fn a_run_right_after_forget_is_refused_for_a_moment() {
        let r = rig(Fake::new(Ok(ok_raw())));
        r.sandbox
            .run_python("chat-1", "1", Limits::default())
            .await
            .expect("run");
        assert!(r.sandbox.forget_session("chat-1"));
        assert_eq!(
            r.sandbox
                .run_python("chat-1", "1", Limits::default())
                .await
                .unwrap_err(),
            SandboxError::BadSession
        );
        assert!(!session_dir(&r, "chat-1").exists(), "nothing was recreated");
        // Another chat is unaffected.
        r.sandbox
            .run_python("chat-2", "1", Limits::default())
            .await
            .expect("another chat");
        tokio::time::sleep(FORGET_WINDOW + Duration::from_millis(100)).await;
        r.sandbox
            .run_python("chat-1", "1", Limits::default())
            .await
            .expect("allowed again after the window");
    }

    #[tokio::test]
    async fn forget_waits_for_a_running_run_and_never_deletes_under_it() {
        let r = rig(Fake::holding(Ok(ok_raw())));
        let hold = r.fake.hold.clone().expect("hold");
        let started = r.fake.started.clone();
        let task = {
            let s = r.sandbox.clone();
            tokio::spawn(async move { s.run_python("chat-1", "1", Limits::default()).await })
        };
        started.notified().await;
        let forgetter = {
            let s = r.sandbox.clone();
            std::thread::spawn(move || s.forget_session("chat-1"))
        };
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(session_dir(&r, "chat-1").exists(), "still running: kept");
        hold.notify_waiters();
        task.await.expect("join").expect("run");
        assert!(
            forgetter.join().expect("join"),
            "removed once the run ended"
        );
        assert!(!session_dir(&r, "chat-1").exists());
    }

    #[tokio::test]
    async fn forget_gives_up_on_a_run_that_does_not_end() {
        let r = rig(Fake::holding(Ok(ok_raw())));
        let started = r.fake.started.clone();
        let s = r.sandbox.clone();
        let _task =
            tokio::spawn(async move { s.run_python("chat-1", "1", Limits::default()).await });
        started.notified().await;
        let s = r.sandbox.clone();
        let result = tokio::task::spawn_blocking(move || s.forget_session("chat-1"))
            .await
            .expect("join");
        assert!(!result, "a running chat is not deleted");
        assert!(session_dir(&r, "chat-1").exists());
    }

    #[tokio::test]
    async fn sweep_orphans_removes_what_is_not_kept_and_spares_a_running_chat() {
        let r = rig(Fake::new(Ok(ok_raw())));
        for id in ["keep", "drop"] {
            r.sandbox
                .run_python(id, "1", Limits::default())
                .await
                .expect("run");
        }
        assert_eq!(r.sandbox.sweep_orphans(&["keep".to_owned()]), 1);
        assert!(session_dir(&r, "keep").exists());
        assert!(!session_dir(&r, "drop").exists());
        // A running chat is spared even when it is not listed.
        let held = rig(Fake::holding(Ok(ok_raw())));
        let started = held.fake.started.clone();
        let hold = held.fake.hold.clone().expect("hold");
        let s = held.sandbox.clone();
        let task = tokio::spawn(async move { s.run_python("live", "1", Limits::default()).await });
        started.notified().await;
        assert_eq!(held.sandbox.sweep_orphans(&[]), 0);
        assert!(session_dir(&held, "live").exists());
        hold.notify_waiters();
        task.await.expect("join").expect("run");
    }

    #[tokio::test]
    async fn an_unsupported_system_answers_unavailable_before_anything_is_written() {
        let dir = tempfile::tempdir().expect("tempdir");
        let install = fake_install(dir.path());
        let sandbox = Sandbox::with_confiner(dir.path().join("sandbox"), Arc::new(Unsupported))
            .with_install(Some(install));
        assert_eq!(
            sandbox
                .run_python("chat-1", "print(1)", Limits::default())
                .await
                .unwrap_err(),
            SandboxError::Unavailable
        );
        assert!(!dir.path().join("sandbox").exists());
        assert_eq!(sandbox.status(), Status::Unavailable);
    }

    #[tokio::test]
    async fn no_python_answers_python_not_found_before_anything_is_written() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fake = Fake::new(Ok(ok_raw()));
        let sandbox =
            Sandbox::with_confiner(dir.path().join("sandbox"), fake.clone()).with_install(None);
        assert_eq!(sandbox.status(), Status::PythonNotFound);
        assert_eq!(
            sandbox
                .run_python("chat-1", "print(1)", Limits::default())
                .await
                .unwrap_err(),
            SandboxError::PythonNotFound
        );
        assert!(!dir.path().join("sandbox").exists());
        assert!(fake.specs.lock().expect("specs").is_empty());
        // The busy mark was released again.
        assert!(sandbox.state().busy.is_empty());
    }

    /// Opt-in native check with the Python found on this computer (run with
    /// `--ignored`): the whole path, runtime copy included, confined.
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "needs a Python on this computer; run by hand with --ignored"]
    async fn real_python_runs_confined_when_one_is_installed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sandbox = Sandbox::new(dir.path().join("sandbox"));
        let Status::Available { version } = sandbox.status() else {
            eprintln!("skipped: no Python found on this computer");
            return;
        };
        eprintln!("found Python {version}");
        let out = sandbox
            .run_python(
                "real-1",
                "import sys
open('made.txt','w').write('x')
print(1+1, sys.flags.isolated)",
                Limits::default(),
            )
            .await;
        eprintln!("REAL RESULT: {out:?}");
        let out = out.expect("a found Python must run confined");
        assert_eq!(
            out.stdout,
            "2 1
",
            "{out:?}"
        );
        assert!(out.artifacts.iter().any(|a| a.name == "made.txt"));
        assert!(sandbox.forget_session("real-1"));
    }

    #[test]
    fn status_reports_the_injected_version_without_running_anything() {
        let dir = tempfile::tempdir().expect("tempdir");
        let install = fake_install(dir.path());
        let sandbox = Sandbox::with_confiner(dir.path().join("sandbox"), Fake::new(Ok(ok_raw())))
            .with_install(Some(install));
        assert_eq!(
            sandbox.status(),
            Status::Available {
                version: "3.13".to_owned()
            }
        );
    }
}
