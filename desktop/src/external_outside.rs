//! Fork (T-1538): launch arguments that name a mail link, a webcal link or an
//! `.ics` file. A path counts only when it is absolute and ends in `.ics`, so
//! a relative name never makes Zephium read a file the launch did not name.
//!
//! What was recognised waits in a small queue (T-1539). The interface is told
//! with one event that carries no content and takes the items one at a time.

use crate::mail::MailtoV1;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use tauri::WebviewWindow;

/// Items that wait for the interface at once; a later one is dropped.
const MAX_PENDING: usize = 4;
static PENDING: Mutex<VecDeque<Outside>> = Mutex::new(VecDeque::new());

/// Something from outside waits and the interface should take it.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:outside-open")]
pub(crate) struct OutsideOpenRequested {
    pub(crate) version: u32,
}

/// One item from outside, as the interface gets it.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum OutsideOpenV1 {
    Mail {
        mailto: MailtoV1,
    },
    CalendarFile {
        name: String,
        total: u32,
        events: Vec<OutsideEventV1>,
    },
    Subscribe {
        url: String,
    },
    Refused {
        reason: OutsideRefusalV1,
    },
}

/// One event of an outside calendar file.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
pub(crate) struct OutsideEventV1 {
    pub(crate) title: String,
    pub(crate) date: String,
}

/// Why an outside item was not opened.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OutsideRefusalV1 {
    Private,
    MailOff,
    NoAccount,
    CalendarOff,
    BadFile,
    BadLink,
}

impl OutsideRefusalV1 {
    fn name(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::MailOff => "mail_off",
            Self::NoAccount => "no_account",
            Self::CalendarOff => "calendar_off",
            Self::BadFile => "bad_file",
            Self::BadLink => "bad_link",
        }
    }
}

/// Appends `item` unless the queue is full. True when it was kept.
fn push_bounded<T>(queue: &mut VecDeque<T>, item: T) -> bool {
    if queue.len() >= MAX_PENDING {
        return false;
    }
    queue.push_back(item);
    true
}

/// Queues what `arguments` name and tells the interface when anything new waits.
pub(super) fn accept(app: &tauri::AppHandle, arguments: &[String]) {
    let mut pushed = false;
    {
        let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
        for item in arguments.iter().filter_map(|argument| classify(argument)) {
            pushed |= push_bounded(&mut pending, item);
        }
    }
    if pushed {
        crate::emit_to_privileged(
            app,
            crate::MAIN_LABEL,
            "zephium:outside-open",
            &OutsideOpenRequested { version: 1 },
        );
    }
}

/// The oldest waiting item, opened or refused; `None` when nothing waits.
#[tauri::command]
#[specta::specta]
pub(crate) async fn outside_take(caller: WebviewWindow) -> Option<OutsideOpenV1> {
    if !crate::authorize(&caller, crate::CallerPolicy::Main, "outside_take") {
        return None;
    }
    let item = PENDING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pop_front()?;
    let kind = match &item {
        Outside::Mail(_) => "mail",
        Outside::Webcal(_) => "webcal",
        Outside::Ics(_) => "ics",
    };
    let opened = resolve(item).await;
    let result = match &opened {
        OutsideOpenV1::Mail { .. } => "mail",
        OutsideOpenV1::CalendarFile { .. } => "calendar_file",
        OutsideOpenV1::Subscribe { .. } => "subscribe",
        OutsideOpenV1::Refused { reason } => reason.name(),
    };
    // Never the address or the path.
    crate::write_diagnostic(format_args!("outside: kind={kind} result={result}"));
    Some(opened)
}

async fn resolve(item: Outside) -> OutsideOpenV1 {
    let refused = |reason| OutsideOpenV1::Refused { reason };
    if crate::private_window::private_in_front() {
        return refused(OutsideRefusalV1::Private);
    }
    match item {
        Outside::Mail(url) => {
            if !crate::mail::enabled() {
                return refused(OutsideRefusalV1::MailOff);
            }
            let Some(mailto) = crate::mail::outside_mailto(&url) else {
                return refused(OutsideRefusalV1::BadLink);
            };
            if !crate::mail::has_account().await {
                return refused(OutsideRefusalV1::NoAccount);
            }
            OutsideOpenV1::Mail { mailto }
        }
        Outside::Webcal(url) => {
            if !crate::calendar::files::calendar_on() {
                return refused(OutsideRefusalV1::CalendarOff);
            }
            OutsideOpenV1::Subscribe { url }
        }
        Outside::Ics(path) => {
            if !crate::calendar::files::calendar_on() {
                return refused(OutsideRefusalV1::CalendarOff);
            }
            match crate::calendar::files::incoming(path).await {
                Some((name, total, events)) => OutsideOpenV1::CalendarFile {
                    name,
                    total,
                    events,
                },
                None => refused(OutsideRefusalV1::BadFile),
            }
        }
    }
}

/// What a launch argument asks Zephium to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outside {
    /// A `mailto:` link, as given (trimmed).
    Mail(String),
    /// A `webcal:` or `webcals:` link with a host, as given (trimmed).
    Webcal(String),
    /// An absolute path to an `.ics` file.
    Ics(std::path::PathBuf),
}

/// Classifies one launch argument. Returns `None` for anything else, including
/// `http` and `https` links, which stay with `external_target`.
pub(crate) fn classify(argument: &str) -> Option<Outside> {
    /// Longest argument taken, in bytes. Longer input is refused before parsing.
    const MAX_ARGUMENT_BYTES: usize = 8192;

    let argument = argument.trim();
    if argument.is_empty() || argument.len() > MAX_ARGUMENT_BYTES || argument.starts_with('-') {
        return None;
    }
    if zephium_mail::mailto::is_mailto(argument) {
        return Some(Outside::Mail(argument.to_owned()));
    }
    if let Ok(url) = tauri::Url::parse(argument) {
        if matches!(url.scheme(), "webcal" | "webcals")
            && url.host_str().is_some_and(|host| !host.is_empty())
        {
            return Some(Outside::Webcal(argument.to_owned()));
        }
    }
    let path = std::path::Path::new(argument);
    (path.is_absolute() && crate::calendar::files::is_ics(path))
        .then(|| Outside::Ics(path.to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_mail_link_is_mail_in_any_case() {
        assert_eq!(
            classify("mailto:a@example.com"),
            Some(Outside::Mail("mailto:a@example.com".to_owned()))
        );
        assert_eq!(
            classify("MailTo:a@example.com"),
            Some(Outside::Mail("MailTo:a@example.com".to_owned()))
        );
        assert_eq!(
            classify("  mailto:a@example.com  "),
            Some(Outside::Mail("mailto:a@example.com".to_owned()))
        );
    }

    #[test]
    fn a_webcal_link_with_a_host_is_webcal() {
        assert_eq!(
            classify("webcal://example.com/work.ics"),
            Some(Outside::Webcal("webcal://example.com/work.ics".to_owned()))
        );
        assert_eq!(
            classify("webcals://example.com/work"),
            Some(Outside::Webcal("webcals://example.com/work".to_owned()))
        );
        assert_eq!(
            classify("WEBCAL://example.com/work"),
            Some(Outside::Webcal("WEBCAL://example.com/work".to_owned()))
        );
        assert_eq!(classify("webcal:work"), None);
    }

    #[test]
    fn an_absolute_ics_path_is_ics_in_any_case() {
        assert_eq!(
            classify(r"C:\x\a.ics"),
            Some(Outside::Ics(PathBuf::from(r"C:\x\a.ics")))
        );
        assert_eq!(
            classify(r"C:\x\A.ICS"),
            Some(Outside::Ics(PathBuf::from(r"C:\x\A.ICS")))
        );
    }

    #[test]
    fn the_queue_keeps_order_and_drops_a_fifth_item() {
        let mut queue = VecDeque::new();
        for item in 1..=4 {
            assert!(push_bounded(&mut queue, item));
        }
        assert!(!push_bounded(&mut queue, 5));
        assert_eq!(queue.into_iter().collect::<Vec<_>>(), [1, 2, 3, 4]);
    }

    #[test]
    fn everything_else_is_none() {
        for argument in [
            "",
            "   ",
            "a.ics",
            "a.ics.exe",
            "https://example.com/a.ics",
            "http://example.com/",
            "--qa-control",
            "webcal:work",
        ] {
            assert_eq!(classify(argument), None, "{argument}");
        }
        let long_path = format!(r"C:\{}.ics", "a".repeat(9000));
        assert_eq!(classify(&long_path), None);
        assert_eq!(classify(&"x".repeat(9000)), None);
    }
}
