//! Best-effort redacted diagnostics for native-engine failure boundaries.
//!
//! Fork (T-985): closed facts from engine code into the app diagnostics log;
//! never a web address, path, cookie or page content.

use std::io::Write;

static SINK: std::sync::OnceLock<fn(std::fmt::Arguments<'_>)> = std::sync::OnceLock::new();

/// Where the engine's closed facts go (the app's diagnostic log); until set,
/// standard error. Set once at startup by the desktop host.
pub fn set_engine_diagnostics(sink: fn(std::fmt::Arguments<'_>)) {
    let _ = SINK.set(sink);
}

/// One closed fact from engine code, on every platform: the app's diagnostic
/// log once a sink is set, otherwise standard error.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub(crate) fn note(fact: std::fmt::Arguments<'_>) {
    match SINK.get() {
        Some(sink) => sink(fact),
        None => write(fact),
    }
}

pub(crate) fn write(arguments: std::fmt::Arguments<'_>) {
    let stderr = std::io::stderr();
    let mut stderr = stderr.lock();
    write_to(&mut stderr, arguments);
}

fn write_to(writer: &mut dyn Write, arguments: std::fmt::Arguments<'_>) {
    let _ = writer.write_fmt(arguments);
    let _ = writer.write_all(b"\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    struct RefusingWriter;

    impl Write for RefusingWriter {
        fn write(&mut self, _buffer: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("injected refusal"))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("injected refusal"))
        }
    }

    #[test]
    fn diagnostics_cannot_escape_native_control_flow() {
        write_to(&mut RefusingWriter, format_args!("typed failure"));
    }

    #[test]
    fn note_without_a_sink_falls_back_to_stderr() {
        note(format_args!("engine: test fact"));
    }
}
