//! The private local pipe between the bridge and the running Zephium (T-1049).
//!
//! Windows only (DEC-121): a named pipe `\\.\pipe\<identity>.mcp` with an
//! owner-only DACL that refuses remote clients. Both ends check that the
//! process on the other end is the same Zephium program before any key proof
//! travels. The server refuses to start when another process already owns the
//! pipe name. On other systems there is no endpoint: every call answers
//! [`EndpointRefusal::NotRunning`].

use std::fmt;

use super::keys::identity_ok;

/// Why the pipe could not be opened, served or trusted. Closed set of codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointRefusal {
    /// No Zephium with this identity is listening (or there is no endpoint on
    /// this system).
    NotRunning,
    /// Another process already owns the pipe name.
    Squatted,
    /// The process on the other end is not the same Zephium program.
    PeerMismatch,
    /// Any other operating-system failure.
    Io,
}

impl EndpointRefusal {
    /// The stable code for diagnostics lines.
    pub fn code(self) -> &'static str {
        match self {
            Self::NotRunning => "not_running",
            Self::Squatted => "squatted",
            Self::PeerMismatch => "peer_mismatch",
            Self::Io => "io",
        }
    }
}

impl fmt::Display for EndpointRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for EndpointRefusal {}

/// The pipe path for `identity` (`\\.\pipe\<identity>.mcp`); `None` for a
/// malformed identity or on a system without an endpoint.
pub fn pipe_name(identity: &str) -> Option<String> {
    if cfg!(windows) && identity_ok(identity) {
        Some(format!(r"\\.\pipe\{identity}.mcp"))
    } else {
        None
    }
}

#[cfg(windows)]
#[path = "endpoint_windows.rs"]
mod platform;

#[cfg(not(windows))]
mod platform {
    //! No endpoint outside Windows (DEC-121).
    use super::EndpointRefusal;

    /// No listener exists on this system.
    pub struct PipeListener {
        _never: std::convert::Infallible,
    }

    impl PipeListener {
        /// Always [`EndpointRefusal::NotRunning`].
        pub fn bind(_identity: &str) -> Result<Self, EndpointRefusal> {
            Err(EndpointRefusal::NotRunning)
        }

        /// Never reached: a `PipeListener` cannot exist here.
        pub async fn accept(&mut self) -> Result<tokio::io::DuplexStream, EndpointRefusal> {
            Err(EndpointRefusal::NotRunning)
        }
    }

    /// Always [`EndpointRefusal::NotRunning`].
    pub fn connect(_identity: &str) -> Result<std::fs::File, EndpointRefusal> {
        Err(EndpointRefusal::NotRunning)
    }
}

pub use platform::{connect, PipeListener};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable() {
        assert_eq!(EndpointRefusal::NotRunning.code(), "not_running");
        assert_eq!(EndpointRefusal::Squatted.code(), "squatted");
        assert_eq!(EndpointRefusal::PeerMismatch.code(), "peer_mismatch");
        assert_eq!(EndpointRefusal::Io.code(), "io");
        assert_eq!(EndpointRefusal::Squatted.to_string(), "squatted");
    }

    #[test]
    fn pipe_name_refuses_a_bad_identity() {
        for bad in [
            "",
            "ab",
            "App.zephium",
            ".app.zephium",
            "app\\zephium",
            "a/b.c",
        ] {
            assert_eq!(pipe_name(bad), None, "{bad:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn pipe_name_is_in_the_local_namespace() {
        assert_eq!(
            pipe_name("app.zephium.custom").as_deref(),
            Some(r"\\.\pipe\app.zephium.custom.mcp")
        );
    }
}
