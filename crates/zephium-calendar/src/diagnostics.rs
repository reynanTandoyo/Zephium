//! Closed facts about failed provider requests (T-748): the operation, the
//! HTTP status and the provider's own short reason code. Never a URL, a
//! token, an address or event text.

use std::sync::OnceLock;

static SINK: OnceLock<fn(std::fmt::Arguments<'_>)> = OnceLock::new();

/// Where the facts go (the app's diagnostic log); until set, nowhere.
pub fn set_sink(sink: fn(std::fmt::Arguments<'_>)) {
    let _ = SINK.set(sink);
}

pub(crate) fn note(fact: std::fmt::Arguments<'_>) {
    if let Some(sink) = SINK.get() {
        sink(fact);
    }
}

/// A provider's reason code when it is a short plain word (`duplicate`,
/// `forbiddenForNonOrganizer`); anything else is left out.
pub(crate) fn reason_code(text: &str) -> &str {
    if !text.is_empty() && text.len() <= 48 && text.bytes().all(|b| b.is_ascii_alphanumeric()) {
        text
    } else {
        "-"
    }
}
