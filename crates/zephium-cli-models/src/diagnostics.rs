//! One closed line per model call (T-935): the app, how it ended and counts.
//! Never prompt text, answer text, a URL or a secret.

use std::sync::OnceLock;

static SINK: OnceLock<fn(std::fmt::Arguments<'_>)> = OnceLock::new();

/// Where the lines go (the app's diagnostic log); until set, nowhere.
pub fn set_sink(sink: fn(std::fmt::Arguments<'_>)) {
    let _ = SINK.set(sink);
}

pub(crate) fn note(fact: std::fmt::Arguments<'_>) {
    if let Some(sink) = SINK.get() {
        sink(fact);
    }
}
