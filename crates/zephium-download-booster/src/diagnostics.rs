//! Closed facts from the booster for the engine's diagnostics log. The engine
//! sets the sink once before the first start; until then facts are dropped.
//! Never a URL, path or error text.

use std::fmt;
use std::sync::OnceLock;

static SINK: OnceLock<fn(fmt::Arguments<'_>)> = OnceLock::new();

/// Where the booster's closed facts go. Set once by the engine; later calls
/// do nothing.
pub fn set_diagnostics_sink(sink: fn(fmt::Arguments<'_>)) {
    let _ = SINK.set(sink);
}

/// One closed fact from booster code.
pub(crate) fn note(fact: fmt::Arguments<'_>) {
    if let Some(sink) = SINK.get() {
        sink(fact);
    }
}
