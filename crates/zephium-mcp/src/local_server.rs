//! Authenticated local MCP server boundary (T-632):
//! - Loopback-only listener (`127.0.0.1` / `[::1]`)
//! - Per-session random bearer token (never passed in argv or inherited env,
//!   never printed in `Debug` or logs)
//! - Strict `Host` and `Origin` validation
//! - Single-profile binding
//! - Refusal when a private window is in front (`private_in_front`)
//! - Category-only audit log (tool class, risk class, result code, duration)

use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// Closed set of refusal codes for the local MCP boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalServerRefusal {
    NonLoopbackBind,
    BadToken,
    BadHost,
    BadOrigin,
    PrivateWindow,
    WrongProfile,
    MalformedRequest,
}

impl LocalServerRefusal {
    pub fn code(self) -> &'static str {
        match self {
            Self::NonLoopbackBind => "non_loopback_bind",
            Self::BadToken => "bad_token",
            Self::BadHost => "bad_host",
            Self::BadOrigin => "bad_origin",
            Self::PrivateWindow => "private_window",
            Self::WrongProfile => "wrong_profile",
            Self::MalformedRequest => "malformed_request",
        }
    }
}

/// High-level tool risk class for category-only audit logging.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolRiskClass {
    Read,
    Change,
    Destructive,
    Outward,
    Transport,
}

impl ToolRiskClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Change => "change",
            Self::Destructive => "destructive",
            Self::Outward => "outward",
            Self::Transport => "transport",
        }
    }
}

/// Category-only audit entry. Never holds tokens, prompts, URLs or arguments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditEntry {
    pub tool_class: &'static str,
    pub risk_class: &'static str,
    pub result_code: &'static str,
    pub duration_ms: u64,
}

/// Per-session 256-bit random token. Redacted in `Debug` so it is never logged.
#[derive(Clone)]
pub struct SessionToken {
    bytes: [u8; 32],
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(<redacted>)")
    }
}

impl SessionToken {
    /// Generates a fresh 256-bit random token using OS-seeded `RandomState` entropy.
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        for chunk in bytes.chunks_exact_mut(8) {
            let mut h = RandomState::new().build_hasher();
            h.write_u64(0x9e37_79b9_7f4a_7c15);
            chunk.copy_from_slice(&h.finish().to_le_bytes());
        }
        Self { bytes }
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self { bytes }
    }

    /// Hex-encoded token for in-memory delivery (never pass on argv or inherited env).
    pub fn to_hex(&self) -> String {
        let mut out = String::with_capacity(64);
        for b in self.bytes {
            use std::fmt::Write as _;
            let _ = write!(out, "{b:02x}");
        }
        out
    }

    /// Constant-time comparison against a hex-encoded candidate.
    pub fn matches_hex(&self, candidate: &str) -> bool {
        let expected = self.to_hex();
        if expected.len() != candidate.len() {
            return false;
        }
        let mut diff = 0u8;
        for (a, b) in expected.bytes().zip(candidate.bytes()) {
            diff |= a ^ b;
        }
        diff == 0
    }
}

/// Configuration for [`LocalMcpServer`].
#[derive(Clone)]
pub struct LocalServerConfig {
    pub profile_id: String,
    pub token: SessionToken,
    pub private_in_front: Arc<AtomicBool>,
    pub bind_ip: IpAddr,
}

impl LocalServerConfig {
    pub fn loopback(profile_id: String, private_in_front: Arc<AtomicBool>) -> Self {
        Self {
            profile_id,
            token: SessionToken::generate(),
            private_in_front,
            bind_ip: IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        }
    }
}

/// Validates that `host` names loopback on `expected_port`.
pub fn valid_loopback_host(host: Option<&str>, expected_port: u16) -> bool {
    let Some(host) = host.map(str::trim) else {
        return false;
    };
    host.eq_ignore_ascii_case(&format!("127.0.0.1:{expected_port}"))
        || host.eq_ignore_ascii_case(&format!("localhost:{expected_port}"))
        || host.eq_ignore_ascii_case(&format!("[::1]:{expected_port}"))
}

/// Validates that an optional `Origin` header, if present, is loopback on `expected_port`.
pub fn valid_loopback_origin(origin: Option<&str>, expected_port: u16) -> bool {
    let Some(origin) = origin.map(str::trim) else {
        // Non-browser local clients may omit Origin.
        return true;
    };
    origin.eq_ignore_ascii_case(&format!("http://127.0.0.1:{expected_port}"))
        || origin.eq_ignore_ascii_case(&format!("http://localhost:{expected_port}"))
        || origin.eq_ignore_ascii_case(&format!("http://[::1]:{expected_port}"))
}

/// Request metadata checked before any MCP payload is admitted.
#[derive(Clone, Debug)]
pub struct LocalRequestCheck<'a> {
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub authorization: Option<&'a str>,
    pub profile_id: &'a str,
}

/// Guarded local MCP server boundary bound to a single profile on loopback.
pub struct LocalMcpServer {
    config: LocalServerConfig,
    port: u16,
    listener: TcpListener,
    audit: Arc<Mutex<Vec<AuditEntry>>>,
}

impl LocalMcpServer {
    /// Binds to an ephemeral loopback port, refusing non-loopback addresses.
    pub async fn bind(config: LocalServerConfig) -> Result<Self, LocalServerRefusal> {
        if !config.bind_ip.is_loopback() {
            return Err(LocalServerRefusal::NonLoopbackBind);
        }
        let addr = SocketAddr::new(config.bind_ip, 0);
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|_| LocalServerRefusal::NonLoopbackBind)?;
        let port = listener
            .local_addr()
            .map_err(|_| LocalServerRefusal::NonLoopbackBind)?
            .port();
        Ok(Self {
            config,
            port,
            listener,
            audit: Arc::new(Mutex::new(Vec::new())),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn token(&self) -> &SessionToken {
        &self.config.token
    }

    pub fn audit_log(&self) -> Vec<AuditEntry> {
        self.audit.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn record_audit(
        &self,
        tool_class: &'static str,
        risk_class: ToolRiskClass,
        result_code: &'static str,
        started: Instant,
    ) {
        let mut log = self.audit.lock().unwrap_or_else(|p| p.into_inner());
        if log.len() >= 1024 {
            log.remove(0);
        }
        log.push(AuditEntry {
            tool_class,
            risk_class: risk_class.as_str(),
            result_code,
            duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        });
    }

    /// Validates token, `Host`, `Origin`, single-profile binding and `private_in_front`.
    pub fn admit(&self, req: &LocalRequestCheck<'_>) -> Result<(), LocalServerRefusal> {
        let started = Instant::now();
        let res = self.check_inner(req);
        let code = match res {
            Ok(()) => "ok",
            Err(r) => r.code(),
        };
        self.record_audit("mcp_request", ToolRiskClass::Transport, code, started);
        res
    }

    fn check_inner(&self, req: &LocalRequestCheck<'_>) -> Result<(), LocalServerRefusal> {
        if self.config.private_in_front.load(Ordering::Acquire) {
            return Err(LocalServerRefusal::PrivateWindow);
        }
        if req.profile_id != self.config.profile_id {
            return Err(LocalServerRefusal::WrongProfile);
        }
        if !valid_loopback_host(req.host, self.port) {
            return Err(LocalServerRefusal::BadHost);
        }
        if !valid_loopback_origin(req.origin, self.port) {
            return Err(LocalServerRefusal::BadOrigin);
        }
        let bearer = req
            .authorization
            .and_then(|h| {
                h.strip_prefix("Bearer ")
                    .or_else(|| h.strip_prefix("bearer "))
            })
            .map(str::trim);
        let Some(candidate) = bearer else {
            return Err(LocalServerRefusal::BadToken);
        };
        if !self.config.token.matches_hex(candidate) {
            return Err(LocalServerRefusal::BadToken);
        }
        Ok(())
    }

    /// Accepts one HTTP connection on loopback and validates headers before answering.
    pub async fn accept_one(&self) -> Result<(), LocalServerRefusal> {
        let (stream, peer) = self
            .listener
            .accept()
            .await
            .map_err(|_| LocalServerRefusal::MalformedRequest)?;
        if !peer.ip().is_loopback() {
            return Err(LocalServerRefusal::NonLoopbackBind);
        }
        self.handle_connection(stream).await
    }

    async fn handle_connection(&self, mut stream: TcpStream) -> Result<(), LocalServerRefusal> {
        let (reader, mut writer) = stream.split();
        let mut lines = BufReader::new(reader).lines();
        let mut host: Option<String> = None;
        let mut origin: Option<String> = None;
        let mut auth: Option<String> = None;
        let mut profile: Option<String> = None;
        let mut line_count = 0usize;

        // Read request line + headers (bounded).
        while let Ok(Some(line)) = lines.next_line().await {
            line_count += 1;
            if line_count > 64 {
                let _ = writer.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
                return Err(LocalServerRefusal::MalformedRequest);
            }
            if line.is_empty() {
                break;
            }
            if let Some((name, val)) = line.split_once(':') {
                let val = val.trim().to_owned();
                if name.eq_ignore_ascii_case("host") {
                    host = Some(val);
                } else if name.eq_ignore_ascii_case("origin") {
                    origin = Some(val);
                } else if name.eq_ignore_ascii_case("authorization") {
                    auth = Some(val);
                } else if name.eq_ignore_ascii_case("x-zephium-profile") {
                    profile = Some(val);
                }
            }
        }

        let check = LocalRequestCheck {
            host: host.as_deref(),
            origin: origin.as_deref(),
            authorization: auth.as_deref(),
            profile_id: profile.as_deref().unwrap_or(""),
        };
        match self.admit(&check) {
            Ok(()) => {
                let _ = writer
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                    .await;
                Ok(())
            }
            Err(refusal) => {
                let status = match refusal {
                    LocalServerRefusal::BadToken => "401 Unauthorized",
                    _ => "403 Forbidden",
                };
                let resp = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
                let _ = writer.write_all(resp.as_bytes()).await;
                Err(refusal)
            }
        }
    }
}

#[cfg(any(test, feature = "fixture"))]
pub mod rmcp_handler {
    use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
    use rmcp::ServerHandler;

    /// Minimal `rmcp` server handler for the authenticated local MCP boundary.
    #[derive(Clone, Default)]
    pub struct ZephiumLocalMcp;

    impl ServerHandler for ZephiumLocalMcp {
        fn get_info(&self) -> ServerConfig {
            ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
                .with_server_info(Implementation::new("zephium-local-mcp", "0.1.0"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn refuses_non_loopback_bind_address() {
        let cfg = LocalServerConfig {
            profile_id: "prof-1".into(),
            token: SessionToken::generate(),
            private_in_front: Arc::new(AtomicBool::new(false)),
            bind_ip: IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)),
        };
        assert_eq!(
            LocalMcpServer::bind(cfg).await.err(),
            Some(LocalServerRefusal::NonLoopbackBind)
        );
    }

    #[tokio::test]
    async fn refuses_bad_token_bad_host_bad_origin_wrong_profile_and_private_window() {
        let private = Arc::new(AtomicBool::new(false));
        let server = LocalMcpServer::bind(LocalServerConfig::loopback(
            "prof-1".into(),
            private.clone(),
        ))
        .await
        .unwrap();
        let port = server.port();
        let valid_auth = format!("Bearer {}", server.token().to_hex());
        let valid_host = format!("127.0.0.1:{port}");

        // 1. Bad/missing token
        assert_eq!(
            server.admit(&LocalRequestCheck {
                host: Some(&valid_host),
                origin: None,
                authorization: Some("Bearer wrong"),
                profile_id: "prof-1",
            }),
            Err(LocalServerRefusal::BadToken)
        );
        assert_eq!(
            server.admit(&LocalRequestCheck {
                host: Some(&valid_host),
                origin: None,
                authorization: None,
                profile_id: "prof-1",
            }),
            Err(LocalServerRefusal::BadToken)
        );

        // 2. Bad Host
        assert_eq!(
            server.admit(&LocalRequestCheck {
                host: Some("evil.example:80"),
                origin: None,
                authorization: Some(&valid_auth),
                profile_id: "prof-1",
            }),
            Err(LocalServerRefusal::BadHost)
        );

        // 3. Bad Origin
        assert_eq!(
            server.admit(&LocalRequestCheck {
                host: Some(&valid_host),
                origin: Some("https://evil.example"),
                authorization: Some(&valid_auth),
                profile_id: "prof-1",
            }),
            Err(LocalServerRefusal::BadOrigin)
        );

        // 4. Wrong profile
        assert_eq!(
            server.admit(&LocalRequestCheck {
                host: Some(&valid_host),
                origin: None,
                authorization: Some(&valid_auth),
                profile_id: "prof-2",
            }),
            Err(LocalServerRefusal::WrongProfile)
        );

        // 5. Private window in front
        private.store(true, Ordering::Release);
        assert_eq!(
            server.admit(&LocalRequestCheck {
                host: Some(&valid_host),
                origin: None,
                authorization: Some(&valid_auth),
                profile_id: "prof-1",
            }),
            Err(LocalServerRefusal::PrivateWindow)
        );
        private.store(false, Ordering::Release);

        // 6. Valid request succeeds
        assert_eq!(
            server.admit(&LocalRequestCheck {
                host: Some(&valid_host),
                origin: Some(&format!("http://localhost:{port}")),
                authorization: Some(&valid_auth),
                profile_id: "prof-1",
            }),
            Ok(())
        );

        // Audit log contains categories only, never the token
        let log = server.audit_log();
        assert_eq!(log.len(), 7);
        assert_eq!(log[0].result_code, "bad_token");
        assert_eq!(log[6].result_code, "ok");
        assert_ne!(format!("{:?}", server.token()), server.token().to_hex());
    }

    #[tokio::test]
    async fn loopback_http_connection_enforces_token_and_origin() {
        let private = Arc::new(AtomicBool::new(false));
        let server = LocalMcpServer::bind(LocalServerConfig::loopback("prof-1".into(), private))
            .await
            .unwrap();
        let port = server.port();
        let tok = server.token().to_hex();

        let srv = tokio::spawn(async move {
            let r1 = server.accept_one().await;
            let r2 = server.accept_one().await;
            (r1, r2)
        });

        // First request: bad token -> 401
        let mut s1 = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s1.write_all(
            format!("POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer bad\r\nX-Zephium-Profile: prof-1\r\n\r\n").as_bytes(),
        )
        .await
        .unwrap();
        let mut buf1 = [0u8; 64];
        let n1 = s1.read(&mut buf1).await.unwrap();
        assert!(String::from_utf8_lossy(&buf1[..n1]).starts_with("HTTP/1.1 401"));

        // Second request: valid token -> 200
        let mut s2 = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s2.write_all(
            format!("POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {tok}\r\nX-Zephium-Profile: prof-1\r\n\r\n").as_bytes(),
        )
        .await
        .unwrap();
        let mut buf2 = [0u8; 64];
        let n2 = s2.read(&mut buf2).await.unwrap();
        assert!(String::from_utf8_lossy(&buf2[..n2]).starts_with("HTTP/1.1 200"));

        let (r1, r2) = srv.await.unwrap();
        assert_eq!(r1, Err(LocalServerRefusal::BadToken));
        assert_eq!(r2, Ok(()));
    }
}
