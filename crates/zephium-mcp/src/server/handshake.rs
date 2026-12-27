//! The bridge handshake (T-989): one JSON line each way, at most
//! [`MAX_HANDSHAKE_LINE`] bytes, within [`HANDSHAKE_DEADLINE`].
//!
//! 1. bridge -> `{"zephium_mcp":1,"app":"<app id>"}`, with `"area":"<area>"`
//!    (`mail`, `calendar` or `browser`) for a connection to one area only
//! 2. server -> `{"nonce":"<64 hex>"}`, or `{"ok":false,"refused":"<code>"}`
//! 3. bridge -> `{"proof":"<hex HMAC-SHA256 of the nonce under the app key>"}`;
//!    with an area, of the nonce, `|` and the area
//! 4. server -> `{"ok":true}`, or `{"ok":false,"refused":"bad_key"}`
//!
//! The key never travels. Refusals are a closed set of codes; no free text
//! crosses the pipe.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::keys::{app_id_ok, new_nonce, nonce_ok, AppKey};
use super::policy::Area;

/// One handshake line, newline included, at most.
pub const MAX_HANDSHAKE_LINE: usize = 512;
/// The whole handshake must finish within this time.
pub const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(5);
/// A refusal line is written within this time, or dropped.
const REFUSAL_WRITE: Duration = Duration::from_secs(1);
/// The only protocol version.
const VERSION: u8 = 1;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    pub zephium_mcp: u8,
    pub app: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
}

/// The area of a wire name; `None` for any other text.
pub fn area_of(name: &str) -> Option<Area> {
    match name {
        "mail" => Some(Area::Mail),
        "calendar" => Some(Area::Calendar),
        "browser" => Some(Area::Browse),
        _ => None,
    }
}

/// What the proof covers: the nonce and, when there is one, the area.
fn proven(nonce: &str, area: Option<&str>) -> String {
    match area {
        Some(area) => format!("{nonce}|{area}"),
        None => nonce.to_owned(),
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Challenge {
    pub nonce: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub proof: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// Why a handshake did not complete. A closed set of codes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandshakeRefusal {
    /// AI access is switched off, or Stop all was pressed.
    Off,
    /// A private window is in front.
    PrivateWindow,
    /// No such app id (never connected, or disconnected).
    UnknownApp,
    /// The proof does not match the app key.
    BadKey,
    /// Too many sessions or handshakes at once.
    Busy,
    /// Not the handshake: bad JSON, too long, too slow or a closed stream.
    Malformed,
    /// A protocol version this program does not speak.
    Version,
}

impl HandshakeRefusal {
    pub fn code(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::PrivateWindow => "private_window",
            Self::UnknownApp => "unknown_app",
            Self::BadKey => "bad_key",
            Self::Busy => "busy",
            Self::Malformed => "malformed",
            Self::Version => "version",
        }
    }

    /// The refusal for a wire code; `None` for any other text.
    pub fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "off" => Self::Off,
            "private_window" => Self::PrivateWindow,
            "unknown_app" => Self::UnknownApp,
            "bad_key" => Self::BadKey,
            "busy" => Self::Busy,
            "malformed" => Self::Malformed,
            "version" => Self::Version,
            _ => return None,
        })
    }

    fn outcome(self) -> Outcome {
        Outcome {
            ok: false,
            refused: Some(self.code().to_owned()),
        }
    }
}

fn line_of<T: Serialize>(value: &T) -> Result<Vec<u8>, HandshakeRefusal> {
    let mut line = serde_json::to_vec(value).map_err(|_| HandshakeRefusal::Malformed)?;
    line.push(b'\n');
    Ok(line)
}

// ---- server side ----------------------------------------------------------

async fn read_line<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<Vec<u8>, HandshakeRefusal> {
    let mut buf = Vec::with_capacity(128);
    (&mut *reader)
        .take(MAX_HANDSHAKE_LINE as u64 + 1)
        .read_until(b'\n', &mut buf)
        .await
        .map_err(|_| HandshakeRefusal::Malformed)?;
    if buf.len() > MAX_HANDSHAKE_LINE || buf.last() != Some(&b'\n') {
        return Err(HandshakeRefusal::Malformed);
    }
    buf.pop();
    Ok(buf)
}

async fn write_line<W: AsyncWrite + Unpin, T: Serialize>(
    writer: &mut W,
    value: &T,
) -> Result<(), HandshakeRefusal> {
    let line = line_of(value)?;
    writer
        .write_all(&line)
        .await
        .map_err(|_| HandshakeRefusal::Malformed)?;
    writer
        .flush()
        .await
        .map_err(|_| HandshakeRefusal::Malformed)
}

fn parse_hello(line: &[u8]) -> Result<Hello, HandshakeRefusal> {
    if let Ok(hello) = serde_json::from_slice::<Hello>(line) {
        return Ok(hello);
    }
    // A newer bridge may send other fields or a larger version number.
    let value: serde_json::Value =
        serde_json::from_slice(line).map_err(|_| HandshakeRefusal::Malformed)?;
    match value.get("zephium_mcp").and_then(serde_json::Value::as_u64) {
        Some(version) if version != u64::from(VERSION) => Err(HandshakeRefusal::Version),
        _ => Err(HandshakeRefusal::Malformed),
    }
}

async fn serve<R, W>(
    reader: &mut R,
    writer: &mut W,
    admit: impl Fn() -> Result<(), HandshakeRefusal>,
    lookup: impl FnOnce(&str) -> Result<AppKey, HandshakeRefusal>,
) -> Result<(String, Option<Area>), HandshakeRefusal>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let hello = parse_hello(&read_line(reader).await?)?;
    if hello.zephium_mcp != VERSION {
        return Err(HandshakeRefusal::Version);
    }
    if !app_id_ok(&hello.app) {
        return Err(HandshakeRefusal::Malformed);
    }
    let area = match hello.area.as_deref() {
        Some(name) => Some(area_of(name).ok_or(HandshakeRefusal::Malformed)?),
        None => None,
    };
    admit()?;
    let key = lookup(&hello.app)?;
    let nonce = new_nonce().ok_or(HandshakeRefusal::Busy)?;
    write_line(
        writer,
        &Challenge {
            nonce: nonce.clone(),
        },
    )
    .await?;
    let proof: Proof = serde_json::from_slice(&read_line(reader).await?)
        .map_err(|_| HandshakeRefusal::Malformed)?;
    let signed = proven(&nonce, hello.area.as_deref());
    if !key.verify(&hello.app, &signed, &proof.proof) {
        return Err(HandshakeRefusal::BadKey);
    }
    write_line(
        writer,
        &Outcome {
            ok: true,
            refused: None,
        },
    )
    .await?;
    Ok((hello.app, area))
}

/// Runs the server side on one connection and returns the app id that proved
/// its key, with the area it asked for. `admit` checks the switch, Stop all, the private window and the
/// session limits before the key is even looked up; `lookup` gives the key of
/// an app id. On every refusal one `{"ok":false,"refused":code}` line is
/// written when the writer still works, in place of the next message.
pub async fn server_handshake<R, W>(
    reader: &mut R,
    writer: &mut W,
    admit: impl Fn() -> Result<(), HandshakeRefusal>,
    lookup: impl FnOnce(&str) -> Result<AppKey, HandshakeRefusal>,
) -> Result<(String, Option<Area>), HandshakeRefusal>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    server_handshake_within(HANDSHAKE_DEADLINE, reader, writer, admit, lookup).await
}

async fn server_handshake_within<R, W>(
    deadline: Duration,
    reader: &mut R,
    writer: &mut W,
    admit: impl Fn() -> Result<(), HandshakeRefusal>,
    lookup: impl FnOnce(&str) -> Result<AppKey, HandshakeRefusal>,
) -> Result<(String, Option<Area>), HandshakeRefusal>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let result = tokio::time::timeout(deadline, serve(reader, writer, admit, lookup))
        .await
        .unwrap_or(Err(HandshakeRefusal::Malformed));
    if let Err(refusal) = result {
        let _ = tokio::time::timeout(REFUSAL_WRITE, write_line(writer, &refusal.outcome())).await;
    }
    result
}

// ---- client side (the bridge) ----------------------------------------------

/// Reads one line byte by byte, so no byte after the newline is consumed and
/// MCP traffic can follow on the same stream. `started + deadline` bounds it
/// between reads; the caller sets a read timeout on the stream so that a
/// silent peer cannot block a read for ever.
fn read_line_sync<S: Read>(
    stream: &mut S,
    started: Instant,
    deadline: Duration,
) -> Result<Vec<u8>, HandshakeRefusal> {
    let mut line = Vec::with_capacity(128);
    let mut byte = [0u8; 1];
    loop {
        if started.elapsed() > deadline {
            return Err(HandshakeRefusal::Malformed);
        }
        match stream.read(&mut byte) {
            Ok(0) => return Err(HandshakeRefusal::Malformed),
            Ok(_) => {
                if byte[0] == b'\n' {
                    return Ok(line);
                }
                line.push(byte[0]);
                if line.len() >= MAX_HANDSHAKE_LINE {
                    return Err(HandshakeRefusal::Malformed);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(HandshakeRefusal::Malformed),
        }
    }
}

fn write_line_sync<S: Write, T: Serialize>(
    stream: &mut S,
    value: &T,
) -> Result<(), HandshakeRefusal> {
    let line = line_of(value)?;
    stream
        .write_all(&line)
        .and_then(|()| stream.flush())
        .map_err(|_| HandshakeRefusal::Malformed)
}

/// The refusal a server line carries, if it is a refusal outcome.
fn refusal_of(line: &[u8]) -> Option<HandshakeRefusal> {
    let outcome: Outcome = serde_json::from_slice(line).ok()?;
    if outcome.ok {
        return None;
    }
    Some(
        outcome
            .refused
            .as_deref()
            .and_then(HandshakeRefusal::from_code)
            .unwrap_or(HandshakeRefusal::Malformed),
    )
}

/// Runs the bridge side: proves the app key without sending it. The stream
/// should have a read timeout of at most [`HANDSHAKE_DEADLINE`]. Nothing past
/// the final newline is read, so MCP can follow on the same stream.
pub fn client_handshake<S: Read + Write>(
    stream: &mut S,
    app_id: &str,
    key: &AppKey,
    area: Option<&str>,
) -> Result<(), HandshakeRefusal> {
    client_handshake_within(HANDSHAKE_DEADLINE, stream, app_id, key, area)
}

fn client_handshake_within<S: Read + Write>(
    deadline: Duration,
    stream: &mut S,
    app_id: &str,
    key: &AppKey,
    area: Option<&str>,
) -> Result<(), HandshakeRefusal> {
    if !app_id_ok(app_id) || area.is_some_and(|name| area_of(name).is_none()) {
        return Err(HandshakeRefusal::Malformed);
    }
    let started = Instant::now();
    write_line_sync(
        stream,
        &Hello {
            zephium_mcp: VERSION,
            app: app_id.to_owned(),
            area: area.map(str::to_owned),
        },
    )?;
    let line = read_line_sync(stream, started, deadline)?;
    if let Some(refusal) = refusal_of(&line) {
        return Err(refusal);
    }
    let challenge: Challenge =
        serde_json::from_slice(&line).map_err(|_| HandshakeRefusal::Malformed)?;
    if !nonce_ok(&challenge.nonce) {
        return Err(HandshakeRefusal::Malformed);
    }
    write_line_sync(
        stream,
        &Proof {
            proof: key.proof(app_id, &proven(&challenge.nonce, area)),
        },
    )?;
    let line = read_line_sync(stream, started, deadline)?;
    let outcome: Outcome =
        serde_json::from_slice(&line).map_err(|_| HandshakeRefusal::Malformed)?;
    match (outcome.ok, outcome.refused) {
        (true, None) => Ok(()),
        (false, Some(code)) => {
            Err(HandshakeRefusal::from_code(&code).unwrap_or(HandshakeRefusal::Malformed))
        }
        _ => Err(HandshakeRefusal::Malformed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Cursor};
    use std::net::TcpStream;
    use tokio::io::{duplex, split, BufReader};
    use tokio::net::TcpListener;

    const APP: &str = "0123456789abcdef01234567";

    fn key() -> AppKey {
        AppKey::generate().expect("random")
    }

    /// Server on a loopback socket, the real sync client in a blocking task.
    async fn pair(
        admit: fn() -> Result<(), HandshakeRefusal>,
        server_key: AppKey,
        client_key: AppKey,
        client_app: &'static str,
    ) -> (
        Result<(String, Option<Area>), HandshakeRefusal>,
        Result<(), HandshakeRefusal>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            let (read, mut write) = split(stream);
            let mut read = BufReader::new(read);
            server_handshake(&mut read, &mut write, admit, |id| {
                if id == APP {
                    Ok(server_key)
                } else {
                    Err(HandshakeRefusal::UnknownApp)
                }
            })
            .await
        });
        let client = tokio::task::spawn_blocking(move || {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("timeout");
            client_handshake(&mut stream, client_app, &client_key, None)
        });
        (server.await.expect("server"), client.await.expect("client"))
    }

    #[tokio::test]
    async fn full_handshake_with_the_right_key() {
        let key = key();
        let (server, client) = pair(|| Ok(()), key.clone(), key, APP).await;
        assert_eq!(server, Ok((APP.to_owned(), None)));
        assert_eq!(client, Ok(()));
    }

    #[tokio::test]
    async fn wrong_key_gives_bad_key() {
        let (server, client) = pair(|| Ok(()), key(), key(), APP).await;
        assert_eq!(server, Err(HandshakeRefusal::BadKey));
        assert_eq!(client, Err(HandshakeRefusal::BadKey));
    }

    #[tokio::test]
    async fn private_window_is_seen_by_the_client() {
        let key = key();
        let (server, client) = pair(
            || Err(HandshakeRefusal::PrivateWindow),
            key.clone(),
            key,
            APP,
        )
        .await;
        assert_eq!(server, Err(HandshakeRefusal::PrivateWindow));
        assert_eq!(client, Err(HandshakeRefusal::PrivateWindow));
    }

    #[tokio::test]
    async fn unknown_app_is_seen_by_the_client() {
        let key = key();
        let (server, client) = pair(|| Ok(()), key.clone(), key, "fedcba987654321012345678").await;
        assert_eq!(server, Err(HandshakeRefusal::UnknownApp));
        assert_eq!(client, Err(HandshakeRefusal::UnknownApp));
    }

    /// Runs the server over a duplex pipe against raw bytes from the test.
    async fn raw_server(
        input: &[u8],
        deadline: Duration,
    ) -> (Result<(String, Option<Area>), HandshakeRefusal>, String) {
        let (mut test_side, server_side) = duplex(4096);
        let (read, mut write) = split(server_side);
        let mut read = BufReader::new(read);
        test_side.write_all(input).await.expect("write");
        let result =
            server_handshake_within(deadline, &mut read, &mut write, || Ok(()), |_| Ok(key()))
                .await;
        drop(write);
        drop(read);
        let mut answer = String::new();
        test_side.read_to_string(&mut answer).await.expect("read");
        (result, answer)
    }

    #[tokio::test]
    async fn long_hello_is_malformed_and_answered() {
        let mut hello = br#"{"zephium_mcp":1,"app":""#.to_vec();
        hello.extend(std::iter::repeat_n(b'a', 600));
        hello.extend_from_slice(b"\"}\n");
        let (result, answer) = raw_server(&hello, Duration::from_secs(5)).await;
        assert_eq!(result, Err(HandshakeRefusal::Malformed));
        assert_eq!(answer, "{\"ok\":false,\"refused\":\"malformed\"}\n");
    }

    #[tokio::test]
    async fn exactly_512_bytes_is_not_too_long() {
        // A valid hello padded with spaces to exactly 512 bytes with newline.
        let mut hello = format!("{{\"zephium_mcp\":1,\"app\":\"{APP}\"}}").into_bytes();
        hello.resize(MAX_HANDSHAKE_LINE - 1, b' ');
        hello.push(b'\n');
        let (result, answer) = raw_server(&hello, Duration::from_millis(200)).await;
        // It got past the length check: the server waits for a proof, which
        // never comes.
        assert_eq!(result, Err(HandshakeRefusal::Malformed));
        assert!(answer.starts_with("{\"nonce\":\""), "{answer}");
        hello.insert(0, b' ');
        let (result, answer) = raw_server(&hello, Duration::from_millis(200)).await;
        assert_eq!(result, Err(HandshakeRefusal::Malformed));
        assert_eq!(answer, "{\"ok\":false,\"refused\":\"malformed\"}\n");
    }

    #[tokio::test]
    async fn bad_hellos_are_refused() {
        for (input, expected) in [
            (&b"not json\n"[..], HandshakeRefusal::Malformed),
            (
                &b"{\"zephium_mcp\":1,\"app\":\"short\"}\n"[..],
                HandshakeRefusal::Malformed,
            ),
            (
                &b"{\"zephium_mcp\":2,\"app\":\"0123456789abcdef01234567\"}\n"[..],
                HandshakeRefusal::Version,
            ),
            (
                &b"{\"zephium_mcp\":999,\"app\":\"x\"}\n"[..],
                HandshakeRefusal::Version,
            ),
            (
                &b"{\"zephium_mcp\":1,\"app\":\"0123456789abcdef01234567\",\"extra\":1}\n"[..],
                HandshakeRefusal::Malformed,
            ),
            (
                &b"{\"zephium_mcp\":1,\"app\":\"0123456789abcdef01234567\"}"[..],
                HandshakeRefusal::Malformed,
            ),
        ] {
            let (result, answer) = raw_server(input, Duration::from_millis(200)).await;
            assert_eq!(result, Err(expected), "{}", String::from_utf8_lossy(input));
            assert!(answer.contains(expected.code()), "{answer}");
        }
    }

    #[tokio::test]
    async fn empty_and_bad_proofs_are_bad_key_or_malformed() {
        for (proof, expected) in [
            ("{\"proof\":\"\"}\n", HandshakeRefusal::BadKey),
            ("{\"proof\":\"zz\"}\n", HandshakeRefusal::BadKey),
            ("{\"nope\":1}\n", HandshakeRefusal::Malformed),
        ] {
            let (mut test_side, server_side) = duplex(4096);
            let (read, mut write) = split(server_side);
            let mut read = BufReader::new(read);
            let hello = format!("{{\"zephium_mcp\":1,\"app\":\"{APP}\"}}\n{proof}");
            test_side.write_all(hello.as_bytes()).await.expect("write");
            let result = server_handshake(&mut read, &mut write, || Ok(()), |_| Ok(key())).await;
            assert_eq!(result, Err(expected), "{proof}");
        }
    }

    #[tokio::test]
    async fn silent_peer_hits_the_server_deadline() {
        let (_test_side, server_side) = duplex(64);
        let (read, mut write) = split(server_side);
        let mut read = BufReader::new(read);
        let started = Instant::now();
        let result = server_handshake_within(
            Duration::from_millis(50),
            &mut read,
            &mut write,
            || Ok(()),
            |_| Ok(key()),
        )
        .await;
        assert_eq!(result, Err(HandshakeRefusal::Malformed));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn silent_server_makes_the_client_fail() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_millis(100)))
            .expect("timeout");
        let started = Instant::now();
        let result = client_handshake(&mut stream, APP, &key(), None);
        assert_eq!(result, Err(HandshakeRefusal::Malformed));
        assert!(started.elapsed() < HANDSHAKE_DEADLINE);
        drop(listener);
    }

    /// Gives one byte per read, slowly, and never a newline.
    struct Dripping;

    impl Read for Dripping {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            std::thread::sleep(Duration::from_millis(20));
            buf[0] = b'x';
            Ok(1)
        }
    }

    impl Write for Dripping {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn slow_server_hits_the_client_deadline() {
        let started = Instant::now();
        let result =
            client_handshake_within(Duration::from_millis(100), &mut Dripping, APP, &key(), None);
        assert_eq!(result, Err(HandshakeRefusal::Malformed));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    /// Reads from fixed bytes, writes into a buffer.
    struct Scripted {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl Read for Scripted {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            std::io::Read::read(&mut self.input, buf)
        }
    }

    impl Write for Scripted {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.output.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn client_refuses_a_bad_server() {
        let nonce = "a".repeat(64);
        for (reply, expected) in [
            (String::new(), HandshakeRefusal::Malformed),
            ("garbage\n".to_owned(), HandshakeRefusal::Malformed),
            ("{\"ok\":true}\n".to_owned(), HandshakeRefusal::Malformed),
            (
                "{\"ok\":false,\"refused\":\"off\"}\n".to_owned(),
                HandshakeRefusal::Off,
            ),
            (
                "{\"ok\":false,\"refused\":\"weird\"}\n".to_owned(),
                HandshakeRefusal::Malformed,
            ),
            (
                "{\"nonce\":\"short\"}\n".to_owned(),
                HandshakeRefusal::Malformed,
            ),
            (
                format!("{{\"nonce\":\"{nonce}\"}}\n"),
                HandshakeRefusal::Malformed,
            ),
            ("x".repeat(600), HandshakeRefusal::Malformed),
        ] {
            let mut stream = Scripted {
                input: Cursor::new(reply.clone().into_bytes()),
                output: Vec::new(),
            };
            assert_eq!(
                client_handshake(&mut stream, APP, &key(), None),
                Err(expected),
                "{reply}"
            );
        }
    }

    #[test]
    fn client_never_sends_the_key() {
        let key = key();
        let nonce = "b".repeat(64);
        let reply = format!("{{\"nonce\":\"{nonce}\"}}\n{{\"ok\":true}}\n");
        let mut stream = Scripted {
            input: Cursor::new(reply.into_bytes()),
            output: Vec::new(),
        };
        assert_eq!(client_handshake(&mut stream, APP, &key, None), Ok(()));
        let sent = String::from_utf8(stream.output).expect("utf8");
        assert!(!sent.contains(&key.to_hex()));
        assert!(sent.contains(&key.proof(APP, &nonce)));
    }

    #[test]
    fn client_refuses_a_bad_app_id_without_writing() {
        let mut stream = Scripted {
            input: Cursor::new(Vec::new()),
            output: Vec::new(),
        };
        assert_eq!(
            client_handshake(&mut stream, "nope", &key(), None),
            Err(HandshakeRefusal::Malformed)
        );
        assert!(stream.output.is_empty());
    }

    /// The server's answer to a hello with `area` and a proof over `signed`.
    async fn area_server(
        area: &str,
        signed: Option<&str>,
    ) -> Result<(String, Option<Area>), HandshakeRefusal> {
        let key = key();
        let (test_side, server_side) = duplex(4096);
        let (read, mut write) = split(server_side);
        let mut read = BufReader::new(read);
        let (test_read, mut test_write) = split(test_side);
        let mut test_read = BufReader::new(test_read);
        let server_key = key.clone();
        let bridge = async {
            let hello = format!("{{\"zephium_mcp\":1,\"app\":\"{APP}\",\"area\":\"{area}\"}}\n");
            test_write.write_all(hello.as_bytes()).await.expect("write");
            let mut line = String::new();
            test_read.read_line(&mut line).await.expect("read");
            if let Ok(challenge) = serde_json::from_str::<Challenge>(&line) {
                let proof = key.proof(APP, &proven(&challenge.nonce, signed));
                let proof = format!("{{\"proof\":\"{proof}\"}}\n");
                test_write.write_all(proof.as_bytes()).await.expect("write");
            }
        };
        let server = server_handshake(&mut read, &mut write, || Ok(()), |_| Ok(server_key));
        tokio::join!(server, bridge).0
    }

    #[tokio::test]
    async fn the_proof_covers_the_area() {
        for (name, area) in [
            ("mail", Area::Mail),
            ("calendar", Area::Calendar),
            ("browser", Area::Browse),
        ] {
            let server = area_server(name, Some(name)).await;
            assert_eq!(server, Ok((APP.to_owned(), Some(area))));
        }
        for signed in [None, Some("calendar")] {
            let server = area_server("mail", signed).await;
            assert_eq!(server, Err(HandshakeRefusal::BadKey));
        }
        for name in ["", "browse", "Mail", "all"] {
            let server = area_server(name, Some(name)).await;
            assert_eq!(server, Err(HandshakeRefusal::Malformed), "{name}");
        }
    }

    #[test]
    fn refusal_codes_round_trip() {
        for refusal in [
            HandshakeRefusal::Off,
            HandshakeRefusal::PrivateWindow,
            HandshakeRefusal::UnknownApp,
            HandshakeRefusal::BadKey,
            HandshakeRefusal::Busy,
            HandshakeRefusal::Malformed,
            HandshakeRefusal::Version,
        ] {
            assert_eq!(HandshakeRefusal::from_code(refusal.code()), Some(refusal));
        }
        assert_eq!(HandshakeRefusal::from_code("anything"), None);
    }
}
