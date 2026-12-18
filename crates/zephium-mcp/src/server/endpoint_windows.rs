//! Windows named pipe of the bridge (T-1049, DEC-121): owner-only DACL, no
//! remote clients, the first instance proves the name is ours, and both ends
//! check that the peer runs the same program image.

use std::ffi::{c_void, OsString};
use std::fs::{File, OpenOptions};
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};

use ::windows::core::{PCWSTR, PWSTR};
use ::windows::Win32::Foundation::{
    LocalFree, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, HANDLE, HLOCAL,
};
use ::windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use ::windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use ::windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
use ::windows::Win32::System::Pipes::{
    GetNamedPipeClientProcessId, GetNamedPipeServerProcessId, WaitNamedPipeW,
};
use ::windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};

use super::{pipe_name, EndpointRefusal};

/// Most bridge connections served at once.
const MAX_INSTANCES: usize = 8;
/// How long a client waits once for a free instance.
const BUSY_WAIT_MS: u32 = 2_000;
/// Longest image path `QueryFullProcessImageNameW` can return.
const MAX_IMAGE_PATH: usize = 32_768;

fn os_code(err: &io::Error) -> Option<u32> {
    err.raw_os_error().map(|code| code as u32)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The string SID of the user this process runs as.
fn current_user_sid() -> Option<String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let token = unsafe { OwnedHandle::from_raw_handle(token.0) };
    let raw = HANDLE(token.as_raw_handle());
    let mut len = 0u32;
    // The first call only reports the size; it fails by design.
    let _ = unsafe { GetTokenInformation(raw, TokenUser, None, 0, &mut len) };
    if len == 0 {
        return None;
    }
    // u64 cells keep TOKEN_USER and its SID pointer aligned.
    let mut buf = vec![0u64; (len as usize).div_ceil(size_of::<u64>())];
    unsafe { GetTokenInformation(raw, TokenUser, Some(buf.as_mut_ptr().cast()), len, &mut len) }
        .ok()?;
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }.ok()?;
    let sid = unsafe { text.to_string() }.ok();
    unsafe {
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
    }
    sid
}

/// A security descriptor that grants the current user alone full access.
struct OwnerOnly(PSECURITY_DESCRIPTOR);

impl OwnerOnly {
    fn new() -> Option<Self> {
        let sddl = wide(&format!("D:P(A;;GA;;;{})", current_user_sid()?));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .ok()?;
        Some(Self(descriptor))
    }
}

impl Drop for OwnerOnly {
    fn drop(&mut self) {
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.0 .0)));
        }
    }
}

/// One server instance of `name`. With `first`, an existing pipe of that name
/// (another process holds it, or all instances are taken) is `Squatted`.
fn create(name: &str, first: bool) -> Result<NamedPipeServer, EndpointRefusal> {
    let descriptor = OwnerOnly::new().ok_or(EndpointRefusal::Io)?;
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0 .0,
        bInheritHandle: false.into(),
    };
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true)
        .max_instances(MAX_INSTANCES)
        .pipe_mode(PipeMode::Byte);
    // `attributes` and its descriptor stay alive for the whole call.
    let made = unsafe {
        options.create_with_security_attributes_raw(
            name,
            (&mut attributes as *mut SECURITY_ATTRIBUTES).cast::<c_void>(),
        )
    };
    made.map_err(|err| match os_code(&err) {
        Some(code) if first && (code == ERROR_ACCESS_DENIED.0 || code == ERROR_PIPE_BUSY.0) => {
            EndpointRefusal::Squatted
        }
        _ => EndpointRefusal::Io,
    })
}

/// The full Win32 image path of process `pid`.
fn image_of(pid: u32) -> Option<PathBuf> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
    let mut buf = vec![0u16; MAX_IMAGE_PATH];
    let mut len = buf.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            HANDLE(process.as_raw_handle()),
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    buf.truncate(len as usize);
    Some(PathBuf::from(OsString::from_wide(&buf)))
}

/// Canonical, lowercased form of `path` for a case-insensitive comparison.
fn comparable(path: &Path) -> Option<String> {
    let canonical = std::fs::canonicalize(path).ok()?;
    Some(canonical.to_str()?.to_lowercase())
}

/// Whether process `pid` runs the same program image as this process.
fn same_program(pid: u32) -> bool {
    let Some(peer) = image_of(pid).as_deref().and_then(comparable) else {
        return false;
    };
    let Some(own) = std::env::current_exe().ok().as_deref().and_then(comparable) else {
        return false;
    };
    peer == own
}

/// The server side of the pipe. Holds one waiting instance at all times, so
/// the name stays owned by this process while it listens.
pub struct PipeListener {
    name: String,
    next: Option<NamedPipeServer>,
}

impl PipeListener {
    /// Creates the first instance of the pipe for `identity`. Must run inside
    /// a Tokio runtime. `Squatted` when another process owns the name.
    pub fn bind(identity: &str) -> Result<Self, EndpointRefusal> {
        let name = pipe_name(identity).ok_or(EndpointRefusal::Io)?;
        let first = create(&name, true)?;
        Ok(Self {
            name,
            next: Some(first),
        })
    }

    /// Waits for the next client. A client that does not run the same program
    /// image is disconnected and answered with `PeerMismatch`. Cancel-safe:
    /// the waiting instance stays in place if this future is dropped.
    /// `Io` when all instances are taken or the OS refuses a new one; the
    /// caller backs off before it calls again.
    pub async fn accept(
        &mut self,
    ) -> Result<impl AsyncRead + AsyncWrite + Unpin + Send, EndpointRefusal> {
        if self.next.is_none() {
            self.next = Some(create(&self.name, false)?);
        }
        let Some(pending) = self.next.as_ref() else {
            return Err(EndpointRefusal::Io);
        };
        if pending.connect().await.is_err() {
            // Replace the broken instance; the new one is made before the old
            // one closes, so the name is never free.
            self.next = create(&self.name, false).ok();
            return Err(EndpointRefusal::Io);
        }
        // Make the next waiting instance before handing this one out.
        let fresh = create(&self.name, false).ok();
        let Some(server) = std::mem::replace(&mut self.next, fresh) else {
            return Err(EndpointRefusal::Io);
        };
        let mut pid = 0u32;
        let known =
            unsafe { GetNamedPipeClientProcessId(HANDLE(server.as_raw_handle()), &mut pid) }
                .is_ok();
        if !(known && same_program(pid)) {
            let _ = server.disconnect();
            return Err(EndpointRefusal::PeerMismatch);
        }
        Ok(server)
    }
}

fn open(name: &str) -> io::Result<File> {
    // Identification level only: the server may not act as this client.
    OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION.0)
        .open(name)
}

/// Opens the pipe of the running Zephium for `identity` (blocking) and checks
/// that the server runs the same program image.
pub fn connect(identity: &str) -> Result<File, EndpointRefusal> {
    let name = pipe_name(identity).ok_or(EndpointRefusal::Io)?;
    let opened = match open(&name) {
        Err(err) if os_code(&err) == Some(ERROR_PIPE_BUSY.0) => {
            let wide_name = wide(&name);
            // Success or timeout, the second open decides.
            let _ = unsafe { WaitNamedPipeW(PCWSTR(wide_name.as_ptr()), BUSY_WAIT_MS) };
            open(&name)
        }
        other => other,
    };
    let pipe = opened.map_err(|err| match os_code(&err) {
        Some(code) if code == ERROR_FILE_NOT_FOUND.0 => EndpointRefusal::NotRunning,
        _ => EndpointRefusal::Io,
    })?;
    let mut pid = 0u32;
    let known =
        unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid) }.is_ok();
    if !(known && same_program(pid)) {
        return Err(EndpointRefusal::PeerMismatch);
    }
    Ok(pipe)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

    use super::*;

    /// A fresh identity per test, so parallel tests never share a pipe.
    fn identity(tag: &str) -> String {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        format!("test{}-{n}.{tag}.zephium", std::process::id())
    }

    #[tokio::test]
    async fn listener_and_client_exchange_a_line_each_way() {
        let id = identity("pair");
        let mut listener = PipeListener::bind(&id).expect("bind");
        let client_id = id.clone();
        let client = tokio::task::spawn_blocking(move || {
            let mut pipe = connect(&client_id).expect("connect");
            pipe.write_all(b"hello\n").expect("client write");
            let mut line = String::new();
            BufReader::new(&mut pipe)
                .read_line(&mut line)
                .expect("client read");
            line
        });
        let stream = listener.accept().await.expect("accept");
        let (read_half, mut write_half) = tokio::io::split(stream);
        let mut line = String::new();
        tokio::io::BufReader::new(read_half)
            .read_line(&mut line)
            .await
            .expect("server read");
        assert_eq!(line, "hello\n");
        write_half
            .write_all(b"world\n")
            .await
            .expect("server write");
        write_half.flush().await.expect("server flush");
        assert_eq!(client.await.expect("client task"), "world\n");
    }

    #[tokio::test]
    async fn a_second_listener_on_the_same_name_is_squatted() {
        let id = identity("twice");
        let _first = PipeListener::bind(&id).expect("bind");
        assert_eq!(
            PipeListener::bind(&id).err(),
            Some(EndpointRefusal::Squatted)
        );
    }

    #[test]
    fn connect_without_a_listener_is_not_running() {
        assert_eq!(
            connect(&identity("none")).err(),
            Some(EndpointRefusal::NotRunning)
        );
    }

    #[test]
    fn bad_identities_are_refused_before_any_pipe() {
        assert_eq!(PipeListener::bind("Bad").err(), Some(EndpointRefusal::Io));
        assert_eq!(connect("Bad").err(), Some(EndpointRefusal::Io));
    }

    #[test]
    fn the_peer_check_knows_its_own_program() {
        assert!(same_program(std::process::id()));
        assert!(!same_program(0));
    }

    #[test]
    fn the_owner_only_descriptor_is_built() {
        assert!(current_user_sid().is_some_and(|sid| sid.starts_with("S-1-")));
        assert!(OwnerOnly::new().is_some());
    }
}
