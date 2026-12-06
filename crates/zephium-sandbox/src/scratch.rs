//! Per-chat scratch folders (`<root>/sessions/<id>/{work,tmp}`).
//!
//! A chat's folder is created on its first run, kept for later runs of the
//! same chat and deleted with the chat. Nothing here ever follows a symlink
//! or junction: a link found where a folder should be is removed as a link
//! and its target is left alone.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::{Artifact, Limits, SandboxError};

/// Longest session id, in bytes.
const MAX_SESSION_ID: usize = 40;
/// Attempts to remove a folder whose file is briefly locked.
const REMOVE_TRIES: u32 = 5;
const REMOVE_PAUSE: Duration = Duration::from_millis(50);
/// Directory entries looked at in one sweep or artifact scan.
const MAX_SCANNED: usize = 10_000;
const MAX_ARTIFACT_NAME: usize = 64;
const SCRIPT_NAME: &str = "main.py";

/// A session id is 1 to 40 bytes of ASCII letters, digits and `-`.
pub(crate) fn valid_session(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_SESSION_ID
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn valid_artifact_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_ARTIFACT_NAME
        && !name.starts_with('.')
        && name != SCRIPT_NAME
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Removes one entry without following a link. True when nothing is left.
fn remove_entry(path: &Path) -> bool {
    for attempt in 0..REMOVE_TRIES {
        let Ok(meta) = fs::symlink_metadata(path) else {
            // Missing (or unreadable parent): nothing we can still remove.
            return !path.exists();
        };
        let kind = meta.file_type();
        let done = if kind.is_symlink() {
            // A directory link needs `remove_dir`, a file link `remove_file`;
            // neither touches the target.
            fs::remove_dir(path).is_ok() || fs::remove_file(path).is_ok()
        } else if kind.is_dir() {
            fs::remove_dir_all(path).is_ok()
        } else {
            fs::remove_file(path).is_ok()
        };
        if done && fs::symlink_metadata(path).is_err() {
            return true;
        }
        if attempt + 1 < REMOVE_TRIES {
            thread::sleep(REMOVE_PAUSE);
        }
    }
    fs::symlink_metadata(path).is_err()
}

fn private_dir(path: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_dir())
        .unwrap_or(false)
}

/// The folder that holds every chat's sandbox folder.
pub(crate) struct Scratch {
    root: PathBuf,
}

impl Scratch {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn sessions(&self) -> PathBuf {
        self.root.join("sessions")
    }

    /// `<root>/sessions/<id>`, `None` for an invalid id.
    pub(crate) fn session_dir(&self, id: &str) -> Option<PathBuf> {
        valid_session(id).then(|| self.sessions().join(id))
    }

    /// Creates `work` and `tmp` for a chat and returns them in that order.
    pub(crate) fn prepare(&self, id: &str) -> Result<(PathBuf, PathBuf), SandboxError> {
        let dir = self.session_dir(id).ok_or(SandboxError::BadSession)?;
        let work = dir.join("work");
        let tmp = dir.join("tmp");
        private_dir(&work).map_err(|_| SandboxError::Io)?;
        private_dir(&tmp).map_err(|_| SandboxError::Io)?;
        // A link planted where a folder belongs is never used.
        if !is_real_dir(&dir) || !is_real_dir(&work) || !is_real_dir(&tmp) {
            return Err(SandboxError::Io);
        }
        Ok((work, tmp))
    }

    /// Removes the whole folder of a chat, retrying a briefly locked file.
    /// True when nothing is left; false for an invalid id.
    pub(crate) fn forget(&self, id: &str) -> bool {
        match self.session_dir(id) {
            Some(dir) => remove_entry(&dir),
            None => false,
        }
    }

    /// Removes every folder under `sessions` that is not a kept, valid id.
    /// Returns how many were removed.
    pub(crate) fn sweep(&self, keep: &[String]) -> usize {
        let Ok(entries) = fs::read_dir(self.sessions()) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.take(MAX_SCANNED).flatten() {
            let name = entry.file_name();
            let kept = name
                .to_str()
                .is_some_and(|n| valid_session(n) && keep.iter().any(|k| k == n));
            if kept {
                continue;
            }
            if remove_entry(&entry.path()) {
                removed += 1;
            }
        }
        removed
    }

    /// The regular files directly in a chat's `work` folder, in name order.
    /// The flag is true when a candidate was left out (too many or too big).
    pub(crate) fn artifacts(&self, id: &str, limits: &Limits) -> (Vec<Artifact>, bool) {
        let Some(dir) = self.session_dir(id) else {
            return (Vec::new(), false);
        };
        let work = dir.join("work");
        if !is_real_dir(&dir) || !is_real_dir(&work) {
            return (Vec::new(), false);
        }
        let Ok(entries) = fs::read_dir(&work) else {
            return (Vec::new(), false);
        };
        let mut cut = false;
        let mut names = Vec::new();
        for (seen, entry) in entries.flatten().enumerate() {
            if seen >= MAX_SCANNED {
                cut = true;
                break;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !valid_artifact_name(&name) {
                continue;
            }
            // `symlink_metadata`: a link or a folder is never a file here.
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.file_type().is_file() {
                names.push((name, meta.len()));
            }
        }
        names.sort();
        let mut out = Vec::new();
        for (name, len) in names {
            if len > limits.max_artifact_bytes as u64 {
                cut = true;
                continue;
            }
            if out.len() >= limits.max_artifacts {
                cut = true;
                break;
            }
            // Read at most one byte past the cap in case the file grew.
            let Ok(file) = fs::File::open(work.join(&name)) else {
                continue;
            };
            let mut bytes = Vec::new();
            let cap = limits.max_artifact_bytes as u64 + 1;
            if file.take(cap).read_to_end(&mut bytes).is_err() {
                continue;
            }
            if bytes.len() > limits.max_artifact_bytes {
                cut = true;
                continue;
            }
            out.push(Artifact { name, bytes });
        }
        (out, cut)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> (tempfile::TempDir, Scratch) {
        let dir = tempfile::tempdir().expect("tempdir");
        let s = Scratch::new(dir.path().join("root"));
        (dir, s)
    }

    /// Makes a directory link (a symlink or, on Windows, a junction).
    fn make_dir_link(link: &Path, target: &Path) -> bool {
        #[cfg(windows)]
        {
            std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
    }

    #[test]
    fn valid_session_table() {
        for bad in [
            "",
            &"a".repeat(41),
            "..",
            ".",
            "a/b",
            "a\\b",
            "a b",
            "caf\u{e9}",
            "a\0b",
            "a:b",
        ] {
            assert!(!valid_session(bad), "{bad:?} must be refused");
        }
        for good in ["abc-123", "A", &"a".repeat(40), "0192-ABCdef"] {
            assert!(valid_session(good), "{good:?} must be accepted");
        }
    }

    #[test]
    fn session_dir_is_none_for_a_bad_id() {
        let (_d, s) = scratch();
        assert!(s.session_dir("../x").is_none());
        let ok = s.session_dir("abc").expect("dir");
        assert!(ok.ends_with(Path::new("sessions").join("abc")));
    }

    #[test]
    fn prepare_creates_work_and_tmp_and_refuses_a_bad_id() {
        let (_d, s) = scratch();
        let (work, tmp) = s.prepare("abc-123").expect("prepare");
        assert!(work.is_dir() && tmp.is_dir());
        assert_eq!(work.file_name().and_then(|n| n.to_str()), Some("work"));
        assert_eq!(tmp.file_name().and_then(|n| n.to_str()), Some("tmp"));
        // A second call keeps what is there.
        fs::write(work.join("keep.txt"), b"x").expect("write");
        s.prepare("abc-123").expect("again");
        assert!(work.join("keep.txt").exists());
        assert_eq!(s.prepare("../evil").unwrap_err(), SandboxError::BadSession);
        assert_eq!(s.prepare("").unwrap_err(), SandboxError::BadSession);
    }

    #[test]
    fn forget_removes_the_folder_with_files_and_is_true_twice() {
        let (_d, s) = scratch();
        let (work, tmp) = s.prepare("chat1").expect("prepare");
        fs::write(work.join("a.txt"), b"a").expect("write");
        fs::create_dir_all(tmp.join("deep/er")).expect("dirs");
        fs::write(tmp.join("deep/er/b.bin"), b"b").expect("write");
        assert!(s.forget("chat1"));
        assert!(!s.session_dir("chat1").expect("dir").exists());
        assert!(s.forget("chat1"), "forgetting a missing chat is still true");
        assert!(!s.forget("../chat1"), "a bad id removes nothing");
    }

    #[test]
    fn sweep_keeps_listed_ids_and_removes_the_rest_and_bad_names() {
        let (_d, s) = scratch();
        s.prepare("keepme").expect("prepare");
        s.prepare("dropme").expect("prepare");
        // Not a valid id: a folder name with a space.
        let odd = s.sessions().join("bad name");
        fs::create_dir_all(&odd).expect("odd");
        // A stray file is removed too.
        fs::write(s.sessions().join("stray.txt"), b"x").expect("stray");
        let removed = s.sweep(&["keepme".to_owned()]);
        assert_eq!(removed, 3);
        assert!(s.session_dir("keepme").expect("dir").exists());
        assert!(!s.session_dir("dropme").expect("dir").exists());
        assert!(!odd.exists());
        // A listed but invalid id is never kept.
        fs::create_dir_all(&odd).expect("odd");
        // Only `bad name` is listed: it is removed, and so is `keepme` now.
        assert_eq!(s.sweep(&["bad name".to_owned()]), 2);
        assert!(!odd.exists());
        // Nothing to sweep when the root does not exist.
        let (_d2, empty) = scratch();
        assert_eq!(empty.sweep(&[]), 0);
    }

    #[test]
    fn sweep_removes_a_link_without_touching_its_target() {
        let (d, s) = scratch();
        let target = d.path().join("outside");
        fs::create_dir_all(&target).expect("target");
        fs::write(target.join("canary.txt"), b"canary").expect("canary");
        fs::create_dir_all(s.sessions()).expect("sessions");
        let link = s.sessions().join("evil");
        if !make_dir_link(&link, &target) {
            eprintln!("skipped: cannot create a junction or symlink on this host");
            return;
        }
        assert_eq!(s.sweep(&[]), 1);
        assert!(fs::symlink_metadata(&link).is_err(), "the link is gone");
        assert_eq!(
            fs::read(target.join("canary.txt")).expect("canary survives"),
            b"canary"
        );
    }

    #[test]
    fn forget_removes_a_linked_session_folder_without_touching_its_target() {
        let (d, s) = scratch();
        let target = d.path().join("outside2");
        fs::create_dir_all(&target).expect("target");
        fs::write(target.join("canary.txt"), b"canary").expect("canary");
        fs::create_dir_all(s.sessions()).expect("sessions");
        let link = s.session_dir("linked").expect("dir");
        if !make_dir_link(&link, &target) {
            eprintln!("skipped: cannot create a junction or symlink on this host");
            return;
        }
        assert!(s.forget("linked"));
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(target.join("canary.txt").exists());
    }

    #[test]
    fn prepare_refuses_a_session_folder_that_is_a_link() {
        let (d, s) = scratch();
        let target = d.path().join("outside3");
        fs::create_dir_all(&target).expect("target");
        fs::create_dir_all(s.sessions()).expect("sessions");
        let link = s.session_dir("linked").expect("dir");
        if !make_dir_link(&link, &target) {
            eprintln!("skipped: cannot create a junction or symlink on this host");
            return;
        }
        assert_eq!(s.prepare("linked").unwrap_err(), SandboxError::Io);
    }

    #[test]
    fn artifacts_skip_unsafe_entries_and_order_by_name() {
        let (_d, s) = scratch();
        let (work, _) = s.prepare("art").expect("prepare");
        fs::write(work.join("main.py"), b"print(1)").expect("main");
        fs::write(work.join(".hidden"), b"h").expect("hidden");
        fs::write(work.join("b.txt"), b"bb").expect("b");
        fs::write(work.join("a.txt"), b"a").expect("a");
        fs::write(work.join("has space.txt"), b"s").expect("space");
        fs::write(work.join("caf\u{e9}.txt"), b"u").expect("unicode");
        fs::create_dir_all(work.join("sub")).expect("sub");
        fs::write(work.join("sub").join("inner.txt"), b"i").expect("inner");
        let (found, cut) = s.artifacts("art", &Limits::default());
        let names: Vec<_> = found.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["a.txt", "b.txt"]);
        assert_eq!(found[0].bytes, b"a");
        assert!(!cut);
    }

    #[test]
    fn artifacts_cap_the_count_and_skip_files_over_the_size_limit() {
        let (_d, s) = scratch();
        let (work, _) = s.prepare("many").expect("prepare");
        for i in 0..12 {
            fs::write(work.join(format!("f{i:02}.txt")), b"x").expect("file");
        }
        let (found, cut) = s.artifacts("many", &Limits::default());
        assert_eq!(found.len(), 8);
        assert_eq!(found[0].name, "f00.txt");
        assert_eq!(found[7].name, "f07.txt");
        assert!(cut, "dropping files is reported");

        let (_d2, s2) = scratch();
        let (work2, _) = s2.prepare("big").expect("prepare");
        let limit = Limits::default().max_artifact_bytes;
        fs::write(work2.join("big.bin"), vec![0u8; limit + 1]).expect("big");
        fs::write(work2.join("exact.bin"), vec![1u8; limit]).expect("exact");
        let (found, cut) = s2.artifacts("big", &Limits::default());
        let names: Vec<_> = found.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["exact.bin"]);
        assert_eq!(found[0].bytes.len(), limit);
        assert!(cut);
    }

    #[test]
    fn artifacts_ignore_links_and_bad_sessions() {
        let (d, s) = scratch();
        let (work, _) = s.prepare("lnk").expect("prepare");
        let target = d.path().join("elsewhere");
        fs::create_dir_all(&target).expect("target");
        fs::write(target.join("secret.txt"), b"s").expect("secret");
        if make_dir_link(&work.join("linked"), &target) {
            let (found, _) = s.artifacts("lnk", &Limits::default());
            assert!(found.is_empty(), "a linked folder is not an artifact");
        } else {
            eprintln!("skipped link part: cannot create a junction or symlink here");
        }
        assert_eq!(s.artifacts("../x", &Limits::default()), (Vec::new(), false));
        assert_eq!(s.artifacts("nope", &Limits::default()), (Vec::new(), false));
    }
}
