//! Fork-owned (T-588, `docs/fork-ask-zephium.md` D12): an isolated, per-chat
//! Python sandbox for Ask Zephium.
//!
//! This crate holds everything that is not specific to one operating system:
//! the bounds a run must keep, the closed errors, the per-chat scratch
//! folders that are deleted together with the chat, and the [`Confiner`]
//! interface a platform runner implements. Every run is confined by a
//! platform runner; where none exists the answer is
//! [`SandboxError::Unavailable`], never an unconfined run.
//!
//! Nothing here starts a process.

#![deny(missing_docs)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::panic))]

use std::ffi::OsString;
use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

mod python;
mod run;
pub(crate) mod scratch;

#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
pub use windows::WindowsConfiner;

pub use run::Sandbox;

/// Upper bound for the wall-clock time of one run.
const MAX_WALL: Duration = Duration::from_secs(30);

/// The bounds of one run. A caller can only tighten the defaults, see
/// [`Limits::checked`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// Wall-clock time after which the run is killed.
    pub wall: Duration,
    /// Memory the confined process may commit, in bytes.
    pub memory_bytes: u64,
    /// CPU time the confined process may use, in seconds.
    pub cpu_seconds: u64,
    /// Bytes of standard output that are kept.
    pub max_stdout: usize,
    /// Bytes of standard error that are kept.
    pub max_stderr: usize,
    /// Files returned from the work folder after a run.
    pub max_artifacts: usize,
    /// Size of one returned file, in bytes.
    pub max_artifact_bytes: usize,
    /// Size of the script, in bytes.
    pub max_script_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            wall: Duration::from_secs(15),
            memory_bytes: 256 * 1024 * 1024,
            cpu_seconds: 20,
            max_stdout: 32 * 1024,
            max_stderr: 8 * 1024,
            max_artifacts: 8,
            max_artifact_bytes: 1024 * 1024,
            max_script_bytes: 16 * 1024,
        }
    }
}

impl Limits {
    /// Returns the limits clamped to what a run may ever use: the wall time
    /// to 1..=30 s and every other field down to its default. A caller can
    /// tighten a bound, never loosen it.
    #[must_use]
    pub fn checked(self) -> Limits {
        let d = Limits::default();
        Limits {
            wall: self.wall.clamp(Duration::from_secs(1), MAX_WALL),
            memory_bytes: self.memory_bytes.min(d.memory_bytes),
            cpu_seconds: self.cpu_seconds.min(d.cpu_seconds),
            max_stdout: self.max_stdout.min(d.max_stdout),
            max_stderr: self.max_stderr.min(d.max_stderr),
            max_artifacts: self.max_artifacts.min(d.max_artifacts),
            max_artifact_bytes: self.max_artifact_bytes.min(d.max_artifact_bytes),
            max_script_bytes: self.max_script_bytes.min(d.max_script_bytes),
        }
    }
}

/// Why a sandbox call failed. Closed on purpose: no path, no script text and
/// no operating system message is ever carried.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxError {
    /// This system has no confining runner.
    Unavailable,
    /// No usable Python was found on this computer.
    PythonNotFound,
    /// The script is empty or larger than the limit.
    ScriptTooLarge,
    /// The chat id is not a valid session name or the session is being removed.
    BadSession,
    /// A run of this chat is active or every global slot is taken.
    Busy,
    /// The confined process could not be started.
    Launch,
    /// The run did not end in time after it was stopped.
    Timeout,
    /// The run was stopped before it finished.
    Stopped,
    /// A file operation failed.
    Io,
}

impl fmt::Display for SandboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "The sandbox is not available on this system.",
            Self::PythonNotFound => "Python is not available on this computer.",
            Self::ScriptTooLarge => "The script is empty or too large.",
            Self::BadSession => "The chat is not valid for the sandbox.",
            Self::Busy => "The sandbox is busy.",
            Self::Launch => "The sandbox could not start the script.",
            Self::Timeout => "The sandbox did not stop in time.",
            Self::Stopped => "The script was stopped.",
            Self::Io => "The sandbox could not use its working folder.",
        })
    }
}

impl std::error::Error for SandboxError {}

/// A file the script left in its work folder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Artifact {
    /// Safe file name (letters, digits, `.`, `_`, `-`).
    pub name: String,
    /// File content, at most [`Limits::max_artifact_bytes`].
    pub bytes: Vec<u8>,
}

/// What a finished run returns, already bounded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunOutput {
    /// Exit code, `None` when the run was killed.
    pub exit_code: Option<i32>,
    /// Cleaned and capped standard output.
    pub stdout: String,
    /// Cleaned and capped standard error.
    pub stderr: String,
    /// True when any output or file was cut.
    pub truncated: bool,
    /// True when the wall time ended the run.
    pub timed_out: bool,
    /// Files left in the work folder.
    pub artifacts: Vec<Artifact>,
}

/// Whether the sandbox can run on this computer. Found without running Python.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Status {
    /// A Python was found.
    Available {
        /// Its version, for example `3.13`.
        version: String,
    },
    /// The system can confine, but no Python was found.
    PythonNotFound,
    /// The system has no confining runner.
    Unavailable,
}

/// What one confined run is told to start. Low level: used by `Sandbox` and
/// its tests.
#[derive(Clone, Debug)]
pub struct Spec {
    /// The program to start (always Zephium's private runtime copy).
    pub program: PathBuf,
    /// Its arguments.
    pub args: Vec<OsString>,
    /// Folder holding the script and its files; it is the working directory.
    pub work: PathBuf,
    /// Private temporary folder.
    pub tmp: PathBuf,
    /// Read-only runtime folder the program needs, if any.
    pub runtime: Option<PathBuf>,
    /// The bounds of this run.
    pub limits: Limits,
}

/// What a confined run produced before any cleaning. Low level: used by
/// `Sandbox` and its tests.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Raw {
    /// Exit code, `None` when the process was killed.
    pub exit_code: Option<i32>,
    /// Standard output, at most the cap of the limits.
    pub stdout: Vec<u8>,
    /// Standard error, at most the cap of the limits.
    pub stderr: Vec<u8>,
    /// True when the wall time ended the run.
    pub timed_out: bool,
    /// True when output past the cap ended the run.
    pub stdout_cut: bool,
}

/// A platform runner that confines one program. Low level: the only code
/// allowed to start a process for the sandbox.
pub trait Confiner: Send + Sync {
    /// Whether this runner can confine at all. [`Unsupported`] cannot, so the
    /// sandbox answers [`SandboxError::Unavailable`] before writing anything.
    fn available(&self) -> bool {
        true
    }

    /// Runs `spec` confined and returns its raw output. Dropping the returned
    /// future must kill the process. Never runs unconfined: when confinement
    /// is impossible the answer is [`SandboxError::Unavailable`].
    fn run<'a>(
        &'a self,
        spec: Spec,
    ) -> Pin<Box<dyn Future<Output = Result<Raw, SandboxError>> + Send + 'a>>;
}

/// The runner of every system without confinement: it always refuses.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unsupported;

impl Confiner for Unsupported {
    fn available(&self) -> bool {
        false
    }

    fn run<'a>(
        &'a self,
        _spec: Spec,
    ) -> Pin<Box<dyn Future<Output = Result<Raw, SandboxError>> + Send + 'a>> {
        Box::pin(async { Err(SandboxError::Unavailable) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_clamps_wall_and_cannot_raise_anything() {
        let big = Limits {
            wall: Duration::from_secs(100),
            memory_bytes: u64::MAX,
            cpu_seconds: 999,
            max_stdout: usize::MAX,
            max_stderr: usize::MAX,
            max_artifacts: 99,
            max_artifact_bytes: usize::MAX,
            max_script_bytes: usize::MAX,
        }
        .checked();
        assert_eq!(big.wall, Duration::from_secs(30));
        assert_eq!(
            Limits {
                wall: Duration::from_secs(15),
                ..big
            },
            Limits::default()
        );
        assert_eq!(big.memory_bytes, 256 * 1024 * 1024);
    }

    #[test]
    fn checked_keeps_tighter_values_and_raises_a_zero_wall_to_one_second() {
        let tight = Limits {
            wall: Duration::ZERO,
            memory_bytes: 64 * 1024 * 1024,
            max_stdout: 10,
            ..Limits::default()
        }
        .checked();
        assert_eq!(tight.wall, Duration::from_secs(1));
        assert_eq!(tight.memory_bytes, 64 * 1024 * 1024);
        assert_eq!(tight.max_stdout, 10);
    }

    #[test]
    fn errors_have_closed_sentences_without_paths() {
        for e in [
            SandboxError::Unavailable,
            SandboxError::PythonNotFound,
            SandboxError::ScriptTooLarge,
            SandboxError::BadSession,
            SandboxError::Busy,
            SandboxError::Launch,
            SandboxError::Timeout,
            SandboxError::Stopped,
            SandboxError::Io,
        ] {
            let s = e.to_string();
            assert!(s.ends_with('.') && !s.contains('\\') && !s.contains('/'));
        }
    }

    #[tokio::test]
    async fn unsupported_refuses_with_unavailable() {
        let spec = Spec {
            program: PathBuf::from("python"),
            args: Vec::new(),
            work: PathBuf::new(),
            tmp: PathBuf::new(),
            runtime: None,
            limits: Limits::default(),
        };
        assert_eq!(
            Unsupported.run(spec).await.unwrap_err(),
            SandboxError::Unavailable
        );
    }
}
