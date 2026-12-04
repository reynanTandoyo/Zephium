//! Fork-owned (T-245): browser-wide plain-text diagnostics log in the profile
//! log folder (`diagnostics::log_dir()`).
//!
//! Every `write_diagnostic(...)` call (startup, tabs, navigation, downloads,
//! extensions, Work, Mail, Calendar, OAuth sign-in steps/failure categories,
//! native host) is mirrored here alongside stderr. Files rotate by size so
//! disk use stays bounded. Lines are sanitized before writing so passwords,
//! tokens, client secrets, email addresses, and full URLs never land on disk.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const LOG_FILE: &str = "zephium-diagnostics.log";
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_ARCHIVES: usize = 2;
const MAX_LINE_BYTES: usize = 512;

struct Sink {
    dir: PathBuf,
    max_bytes: u64,
}

impl Sink {
    fn new(dir: PathBuf, max_bytes: u64) -> Self {
        Self { dir, max_bytes }
    }

    fn path(&self) -> PathBuf {
        self.dir.join(LOG_FILE)
    }

    fn archive_path(&self, index: usize) -> PathBuf {
        self.dir.join(format!("zephium-diagnostics.{index}.log"))
    }

    fn rotate_if_needed(&self, incoming_len: u64) {
        let current = self.path();
        let Ok(meta) = fs::metadata(&current) else {
            return;
        };
        if meta.len().saturating_add(incoming_len) <= self.max_bytes {
            return;
        }
        // Shift .1 -> .2, current -> .1, dropping the oldest archive.
        for index in (1..=MAX_ARCHIVES).rev() {
            let dst = self.archive_path(index);
            if index == MAX_ARCHIVES {
                let _ = fs::remove_file(&dst);
            }
            let src = if index == 1 {
                current.clone()
            } else {
                self.archive_path(index - 1)
            };
            if src.exists() {
                let _ = fs::rename(&src, &dst);
            }
        }
    }

    fn write_entry(&self, line: &str) {
        let _ = fs::create_dir_all(&self.dir);
        self.rotate_if_needed(line.len() as u64 + 1);
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        if let Ok(mut file) = options.open(self.path()) {
            let _ = file.write_all(line.as_bytes());
            let _ = file.write_all(b"\n");
        }
    }
}

fn writer_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// Appends one sanitized diagnostic line to the profile log file when the
/// diagnostics log directory has been initialized. Best-effort: never panics.
pub(crate) fn append(millis: u128, session: u128, pid: u32, arguments: fmt::Arguments<'_>) {
    let Some(dir) = crate::diagnostics::log_dir() else {
        return;
    };
    let raw = format!("{arguments}");
    let clean = sanitize_line(&raw);
    let entry = format!("ts_ms={millis} session={session}-{pid} {clean}");
    let Ok(_guard) = writer_lock().try_lock() else {
        // Never deadlock if a re-entrant call or panic hook arrives while
        // the lock is held.
        return;
    };
    Sink::new(dir.to_path_buf(), MAX_FILE_BYTES).write_entry(&entry);
}

/// Strips control characters, full URLs, email addresses, and common token/secret
/// shapes, then bounds the line length.
pub(crate) fn sanitize_line(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(MAX_LINE_BYTES));
    for (idx, token) in input.split_whitespace().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let cleaned = sanitize_token(token);
        out.push_str(&cleaned);
        if out.len() >= MAX_LINE_BYTES {
            break;
        }
    }
    if out.len() > MAX_LINE_BYTES {
        let mut cut = MAX_LINE_BYTES;
        while cut > 0 && !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str("...");
    }
    out
}

fn sanitize_token(token: &str) -> String {
    let trimmed = token.trim_matches(|c: char| c.is_control());
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower.starts_with("mailto:")
    {
        return "[redacted-url]".to_owned();
    }
    if trimmed.contains("GOCSPX-") || lower.starts_with("bearer") || lower.contains("token=") {
        return "[redacted-secret]".to_owned();
    }
    if let Some((key, val)) = trimmed.split_once('=') {
        let key_lower = key.to_ascii_lowercase();
        if key_lower.contains("secret")
            || key_lower.contains("password")
            || key_lower.contains("token")
            || key_lower.contains("client_id")
            || key_lower.contains("email")
            || key_lower.contains("url")
        {
            return format!("{key}=[redacted]");
        }
        if looks_like_url(val) {
            return format!("{key}=[redacted-url]");
        }
        if looks_like_email(val) {
            return format!("{key}=[redacted-email]");
        }
    }
    if looks_like_email(trimmed) {
        return "[redacted-email]".to_owned();
    }
    trimmed.to_owned()
}

fn looks_like_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower.starts_with("mailto:")
}

fn looks_like_email(value: &str) -> bool {
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_urls_emails_and_secrets_while_keeping_categories() {
        let line = sanitize_line(
            "oauth: command=sign_in ok=false category=denied user=alice@example.com url=https://accounts.google.com/o/oauth2?code=abc GOCSPX-secret123",
        );
        assert!(line.contains("oauth: command=sign_in ok=false category=denied"));
        assert!(!line.contains("alice@example.com"));
        assert!(!line.contains("accounts.google.com"));
        assert!(!line.contains("GOCSPX-secret123"));
        assert!(line.contains("user=[redacted-email]"));
        assert!(line.contains("url=[redacted]"));
        assert!(line.contains("[redacted-secret]"));
    }

    #[test]
    fn flattens_newlines_and_bounds_long_lines() {
        let long = format!("startup: {}\nsecond-line", "a".repeat(MAX_LINE_BYTES * 2));
        let clean = sanitize_line(&long);
        assert!(!clean.contains('\n'));
        assert!(!clean.contains('\r'));
        assert!(clean.len() <= MAX_LINE_BYTES + 3);
    }

    #[test]
    fn rotates_log_files_when_size_limit_is_exceeded() {
        let tmp = std::env::temp_dir().join(format!(
            "zephium-diag-log-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let sink = Sink::new(tmp.clone(), 64);
        sink.write_entry("entry-one-aaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        sink.write_entry("entry-two-bbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        sink.write_entry("entry-three-cccccccccccccccccccccccccc");

        let current = fs::read_to_string(sink.path()).unwrap();
        let archive1 = fs::read_to_string(sink.archive_path(1)).unwrap();
        assert!(current.contains("entry-three"));
        assert!(archive1.contains("entry-two"));
        assert!(sink.archive_path(2).exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
