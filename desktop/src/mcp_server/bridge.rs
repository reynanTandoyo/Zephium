//! The `--mcp-bridge` mode of Zephium's program (T-989, T-1062): an outside AI
//! app starts the program with piped stdio, and it relays MCP lines between
//! that stdio and the running Zephium over the private pipe. It returns from
//! `main` before any window or Tauri starts, so this module is synchronous,
//! std only and runs no async runtime.
//!
//! Every failure is one stderr line `zephium-mcp-bridge: <code>` from a closed
//! set and exit code 2. The key, the identity and the app id are never
//! printed.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::ExitCode;
use std::sync::mpsc;
use std::sync::Arc;

use zephium_mcp::server::endpoint::{self, EndpointRefusal};
use zephium_mcp::server::handshake::{area_of, client_handshake};
use zephium_mcp::server::keys::{app_id_ok, identity_ok};
use zephium_mcp::server::limits::MAX_MESSAGE_BYTES;

use super::credentials;

/// What the stderr line starts with.
const PREFIX: &str = "zephium-mcp-bridge";
/// The exit code of every failure.
const FAILED: u8 = 2;

/// The values the bridge needs, taken from the arguments.
#[derive(Debug, PartialEq, Eq)]
struct Args {
    identity: String,
    app: String,
    area: Option<String>,
}

/// Parses the arguments after the program name. Only this exact form is
/// accepted: `--mcp-bridge --identity <identity> --app <app-id>`, optionally
/// followed by `--area <mail|calendar|browser>`.
fn parse_args<I>(args: I) -> Option<Args>
where
    I: IntoIterator<Item = OsString>,
{
    let mut args = args.into_iter();
    let mut next = |expected: &str| {
        args.next()
            .and_then(|arg| arg.into_string().ok())
            .filter(|arg| expected.is_empty() || arg == expected)
    };
    next("--mcp-bridge")?;
    next("--identity")?;
    let identity = next("")?;
    next("--app")?;
    let app = next("")?;
    let area = match args.next() {
        None => None,
        Some(flag) if flag == "--area" => {
            let area = args.next()?.into_string().ok()?;
            area_of(&area)?;
            Some(area)
        }
        Some(_) => return None,
    };
    if args.next().is_some() || !identity_ok(&identity) || !app_id_ok(&app) {
        return None;
    }
    Some(Args {
        identity,
        app,
        area,
    })
}

fn fail(code: &str) -> ExitCode {
    // Not `eprintln!`: it panics when stderr is closed.
    let _ = writeln!(io::stderr(), "{PREFIX}: {code}");
    ExitCode::from(FAILED)
}

/// Why a pump stopped.
#[derive(Debug, PartialEq, Eq)]
enum PumpEnd {
    /// The source ended (a last line without a newline is still passed on).
    Eof,
    /// A line is longer than the limit.
    TooLarge,
    /// Reading or writing failed.
    Io,
}

/// Copies `from` to `to` line by line, writing each line with its newline and
/// flushing after it. A line has at most `max` bytes without its line end;
/// a longer one stops the pump before anything of it is written. Empty lines
/// are dropped and `\r\n` is passed on as `\n`.
fn pump<R: Read, W: Write>(from: R, to: &mut W, max: usize) -> PumpEnd {
    let mut from = BufReader::new(from);
    let mut line = Vec::new();
    loop {
        line.clear();
        // One byte for the newline and one more to tell "exactly max" from
        // "longer than max" without reading the rest of a huge line.
        let limit = u64::try_from(max).unwrap_or(u64::MAX).saturating_add(2);
        match (&mut from).take(limit).read_until(b'\n', &mut line) {
            Ok(0) => return PumpEnd::Eof,
            Ok(_) => {}
            Err(_) => return PumpEnd::Io,
        }
        let complete = line.last() == Some(&b'\n');
        if complete {
            line.pop();
        }
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if line.len() > max {
            return PumpEnd::TooLarge;
        }
        if !line.is_empty() {
            line.push(b'\n');
            if to.write_all(&line).and_then(|()| to.flush()).is_err() {
                return PumpEnd::Io;
            }
        }
        if !complete {
            return PumpEnd::Eof;
        }
    }
}

/// One shared handle of the pipe. The pipe is opened for blocking I/O, where
/// Windows lets only one call run on a handle at a time: a read that waits
/// for the next message would hold up every write. So the reading side polls
/// and reads only when bytes are there, and the writing side is never held up.
#[derive(Clone)]
struct Pipe(Arc<File>);

impl Read for Pipe {
    #[cfg(windows)]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        use std::os::windows::io::AsRawHandle as _;
        use std::time::Duration;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Pipes::PeekNamedPipe;

        const FASTEST: Duration = Duration::from_millis(1);
        const SLOWEST: Duration = Duration::from_millis(20);
        let mut pause = FASTEST;
        loop {
            let mut available = 0u32;
            // SAFETY: the handle belongs to `self.0`, which outlives the call;
            // `available` is a valid out value and the other ones are null.
            let peeked = unsafe {
                PeekNamedPipe(
                    HANDLE(self.0.as_raw_handle()),
                    None,
                    0,
                    None,
                    Some(&mut available),
                    None,
                )
            };
            if peeked.is_err() {
                // The other end closed the pipe: end of input.
                return Ok(0);
            }
            if available > 0 {
                return (&*self.0).read(buf);
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(SLOWEST);
        }
    }

    #[cfg(not(windows))]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buf)
    }
}

impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self.0).write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self.0).flush()
    }
}

/// Where the relay stopped, from the first side that ended.
fn relay(pipe: Pipe) -> PumpEnd {
    let (done, ended) = mpsc::channel();
    let inbound = done.clone();
    let mut to_pipe = pipe.clone();
    std::thread::spawn(move || {
        let _ = inbound.send(pump(io::stdin().lock(), &mut to_pipe, MAX_MESSAGE_BYTES));
    });
    let mut from_pipe = pipe;
    std::thread::spawn(move || {
        let mut stdout = io::stdout().lock();
        let _ = done.send(pump(&mut from_pipe, &mut stdout, MAX_MESSAGE_BYTES));
    });
    // Returning from `main` ends the other thread with the process.
    ended.recv().unwrap_or(PumpEnd::Io)
}

/// Sets the Windows vault namespace to the app's identity, so the key is read
/// from the target the app wrote it to. Only Windows names its targets by
/// identity; elsewhere there is nothing to set and the step passes.
#[cfg(windows)]
fn set_vault_identity(identity: &str) -> bool {
    zephium_credentials::set_windows_identity(identity).is_ok()
}

#[cfg(not(windows))]
fn set_vault_identity(_identity: &str) -> bool {
    true
}

/// Sets the vault identity, then reads the app's key. The Windows credential
/// target carries the build prefix only after the identity is set, so the
/// order is fixed here: a refused identity ends before the first read.
/// Failures are the bridge's closed codes.
fn identify_then_read<K, S, R>(
    identity: &str,
    app: &str,
    set: S,
    read: R,
) -> Result<K, &'static str>
where
    S: FnOnce(&str) -> bool,
    R: FnOnce(&str, &str) -> Option<K>,
{
    if !set(identity) {
        return Err("bad_arguments");
    }
    read(identity, app).ok_or("no_key")
}

/// Runs the bridge and returns the exit code of the program.
pub(crate) fn run() -> ExitCode {
    let Some(args) = parse_args(std::env::args_os().skip(1)) else {
        return fail("bad_arguments");
    };
    let key = match identify_then_read(
        &args.identity,
        &args.app,
        set_vault_identity,
        credentials::read_key,
    ) {
        Ok(key) => key,
        Err(code) => return fail(code),
    };
    let file = match endpoint::connect(&args.identity) {
        Ok(file) => file,
        Err(EndpointRefusal::PeerMismatch) => return fail("peer_mismatch"),
        // Not running, or a pipe that cannot be opened: nothing to talk to.
        Err(_) => return fail("not_running"),
    };
    if let Err(refusal) = client_handshake(&mut &file, &args.app, &key, args.area.as_deref()) {
        return fail(&format!("refused:{}", refusal.code()));
    }
    match relay(Pipe(Arc::new(file))) {
        PumpEnd::TooLarge => fail("too_large"),
        PumpEnd::Eof | PumpEnd::Io => {
            let _ = writeln!(io::stderr(), "{PREFIX}: closed");
            ExitCode::SUCCESS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const IDENTITY: &str = "app.zephium.custom";
    const APP: &str = "0123456789abcdef01234567";

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn exact() -> Vec<OsString> {
        os(&["--mcp-bridge", "--identity", IDENTITY, "--app", APP])
    }

    #[test]
    fn arguments_accept_the_exact_form() {
        assert_eq!(
            parse_args(exact()),
            Some(Args {
                identity: IDENTITY.to_owned(),
                app: APP.to_owned(),
                area: None
            })
        );
    }

    #[test]
    fn arguments_accept_one_area_at_the_end() {
        for area in ["mail", "calendar", "browser"] {
            let args = parse_args([exact(), os(&["--area", area])].concat()).expect("accepted");
            assert_eq!(args.area.as_deref(), Some(area));
        }
    }

    #[test]
    fn arguments_refuse_everything_else() {
        let cases: Vec<Vec<OsString>> = vec![
            os(&[]),
            os(&["--mcp-bridge"]),
            // A missing value.
            os(&["--mcp-bridge", "--identity", IDENTITY, "--app"]),
            os(&["--mcp-bridge", "--identity"]),
            // Extra arguments.
            [exact(), os(&["extra"])].concat(),
            [exact(), os(&["--app", APP])].concat(),
            // A bad, missing or repeated area.
            [exact(), os(&["--area"])].concat(),
            [exact(), os(&["--area", "browse"])].concat(),
            [exact(), os(&["--area", "mail", "extra"])].concat(),
            // Another order, or another flag name.
            os(&["--mcp-bridge", "--app", APP, "--identity", IDENTITY]),
            os(&["--identity", IDENTITY, "--mcp-bridge", "--app", APP]),
            os(&["--mcp-bridge", "--identity", IDENTITY, "--application", APP]),
            os(&["--mcp-bridge=1", "--identity", IDENTITY, "--app", APP]),
            // A bad identity.
            os(&["--mcp-bridge", "--identity", "", "--app", APP]),
            os(&["--mcp-bridge", "--identity", "App.Zephium", "--app", APP]),
            os(&["--mcp-bridge", "--identity", "a\\b.c", "--app", APP]),
            os(&["--mcp-bridge", "--identity", ".app.zephium", "--app", APP]),
            // A bad app id.
            os(&["--mcp-bridge", "--identity", IDENTITY, "--app", ""]),
            os(&["--mcp-bridge", "--identity", IDENTITY, "--app", "0123"]),
            os(&[
                "--mcp-bridge",
                "--identity",
                IDENTITY,
                "--app",
                "0123456789ABCDEF01234567",
            ]),
            os(&[
                "--mcp-bridge",
                "--identity",
                IDENTITY,
                "--app",
                "0123456789abcdef012345678",
            ]),
        ];
        for case in cases {
            assert_eq!(parse_args(case.clone()), None, "{case:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn arguments_refuse_text_that_is_not_utf8() {
        use std::os::windows::ffi::OsStringExt as _;
        let bad = OsString::from_wide(&[0xD800]);
        let args = vec![
            OsString::from("--mcp-bridge"),
            OsString::from("--identity"),
            bad,
            OsString::from("--app"),
            OsString::from(APP),
        ];
        assert_eq!(parse_args(args), None);
    }

    /// Counts the flushes and keeps what was written.
    #[derive(Default)]
    struct Sink {
        bytes: Vec<u8>,
        flushes: usize,
        /// Bytes written at the time of each flush.
        flushed_at: Vec<usize>,
    }

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.bytes.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flushes += 1;
            self.flushed_at.push(self.bytes.len());
            Ok(())
        }
    }

    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn pump_copies_lines_and_flushes_after_each() {
        let mut sink = Sink::default();
        let input = b"{\"a\":1}\n{\"b\":2}\n";
        assert_eq!(pump(Cursor::new(&input[..]), &mut sink, 64), PumpEnd::Eof);
        assert_eq!(sink.bytes, input);
        assert_eq!(sink.flushes, 2);
        assert_eq!(sink.flushed_at, vec![8, 16]);
    }

    #[test]
    fn pump_passes_a_last_line_without_a_newline_and_drops_blank_lines() {
        let mut sink = Sink::default();
        let input = b"one\r\n\n\r\ntwo";
        assert_eq!(pump(Cursor::new(&input[..]), &mut sink, 64), PumpEnd::Eof);
        assert_eq!(sink.bytes, b"one\ntwo\n");
    }

    #[test]
    fn pump_of_nothing_writes_nothing() {
        let mut sink = Sink::default();
        assert_eq!(pump(Cursor::new(&b""[..]), &mut sink, 64), PumpEnd::Eof);
        assert!(sink.bytes.is_empty());
        assert_eq!(sink.flushes, 0);
    }

    #[test]
    fn pump_refuses_an_oversized_line_and_writes_none_of_it() {
        let mut sink = Sink::default();
        let input = b"ok\n123456789\nafter\n";
        assert_eq!(
            pump(Cursor::new(&input[..]), &mut sink, 8),
            PumpEnd::TooLarge
        );
        assert_eq!(sink.bytes, b"ok\n");
    }

    #[test]
    fn pump_limit_is_exact_and_counts_the_line_without_its_end() {
        for ending in ["\n", "\r\n", ""] {
            let at_limit = format!("{}{ending}", "x".repeat(8));
            let mut sink = Sink::default();
            assert_eq!(
                pump(Cursor::new(at_limit.as_bytes()), &mut sink, 8),
                PumpEnd::Eof,
                "{ending:?}"
            );
            assert_eq!(sink.bytes.len(), 9);

            let over = format!("{}{ending}", "x".repeat(9));
            let mut sink = Sink::default();
            assert_eq!(
                pump(Cursor::new(over.as_bytes()), &mut sink, 8),
                PumpEnd::TooLarge,
                "{ending:?}"
            );
            assert!(sink.bytes.is_empty());
        }
    }

    #[test]
    fn pump_refuses_a_line_over_the_real_message_limit() {
        let mut input = vec![b'x'; MAX_MESSAGE_BYTES + 1];
        input.push(b'\n');
        let mut sink = Sink::default();
        assert_eq!(
            pump(Cursor::new(input), &mut sink, MAX_MESSAGE_BYTES),
            PumpEnd::TooLarge
        );
        assert!(sink.bytes.is_empty());
    }

    #[test]
    fn pump_stops_when_the_writer_fails() {
        assert_eq!(
            pump(Cursor::new(&b"line\n"[..]), &mut Broken, 64),
            PumpEnd::Io
        );
    }

    #[test]
    fn pump_stops_when_the_reader_fails() {
        struct Failing;
        impl Read for Failing {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }
        let mut sink = Sink::default();
        assert_eq!(pump(Failing, &mut sink, 64), PumpEnd::Io);
    }

    #[test]
    fn the_identity_is_set_before_the_first_key_read() {
        let events = std::cell::RefCell::new(Vec::new());
        let key = identify_then_read(
            IDENTITY,
            APP,
            |identity| {
                events.borrow_mut().push(format!("set {identity}"));
                true
            },
            |identity, app| {
                events.borrow_mut().push(format!("read {identity} {app}"));
                Some(7u8)
            },
        );
        assert_eq!(key, Ok(7));
        assert_eq!(
            events.into_inner(),
            [format!("set {IDENTITY}"), format!("read {IDENTITY} {APP}")]
        );
    }

    #[test]
    fn a_refused_identity_ends_before_the_first_key_read() {
        let mut reads = 0;
        let refused = identify_then_read(
            IDENTITY,
            APP,
            |_| false,
            |_, _| {
                reads += 1;
                Some(7u8)
            },
        );
        assert_eq!(refused, Err("bad_arguments"));
        assert_eq!(reads, 0);
    }

    #[test]
    fn a_missing_key_after_the_identity_ends_with_no_key() {
        let missing: Result<u8, &str> = identify_then_read(IDENTITY, APP, |_| true, |_, _| None);
        assert_eq!(missing, Err("no_key"));
    }
}
