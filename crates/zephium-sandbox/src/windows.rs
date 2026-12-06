//! The Windows runner (T-566): one program in a fresh AppContainer inside a
//! Job Object.
//!
//! * The process runs under an AppContainer token with no capabilities and
//!   the "all application packages" group switched off (a less privileged
//!   AppContainer). The package has no network capability, so no socket
//!   works, and it has an access control entry only on the folders granted
//!   below, so nothing of the person's files, Zephium's data or other apps is
//!   reachable.
//! * The Job Object kills the whole tree when its handle closes, allows one
//!   active process (no child can start), limits memory and CPU time, ends
//!   the process on an unhandled exception and blocks desktop, clipboard,
//!   display, atom, handle and system-parameter access.
//! * The profile is created for one run and deleted when it ends, also after
//!   a timeout, a panic or when the future is dropped. When no profile can be
//!   created the run fails closed with [`SandboxError::Unavailable`]; a
//!   program is never started unconfined.
//!
//! The honest limit: Windows lets every process read the system files it
//! grants to all packages (system DLLs and the like). Nothing of the
//! person's files, of Zephium's data or of the network is reachable.
//!
//! The approach follows `zephium-app`'s `work_commands` LPAC runner (profile
//! with no capabilities, SDDL grants through exclusive no-follow handles,
//! suspended start, token verified before the first instruction); it is
//! re-implemented here so this crate does not depend on that one.

use std::collections::hash_map::RandomState;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::future::Future;
use std::hash::{BuildHasher, Hasher};
use std::io::Read;
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ::windows::core::{BOOL, PCWSTR, PWSTR};
use ::windows::Win32::Foundation::{
    LocalFree, SetHandleInformation, HANDLE, HANDLE_FLAGS, HANDLE_FLAG_INHERIT, HLOCAL,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use ::windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT,
};
use ::windows::Win32::Security::Isolation::{CreateAppContainerProfile, DeleteAppContainerProfile};
use ::windows::Win32::Security::{
    CopySid, EqualSid, FreeSid, GetLengthSid, GetSecurityDescriptorDacl, GetSecurityDescriptorSacl,
    GetTokenInformation, TokenAppContainerSid, TokenGroups, TokenIsAppContainer, TokenUser,
    DACL_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES,
    TOKEN_APPCONTAINER_INFORMATION, TOKEN_GROUPS, TOKEN_QUERY, TOKEN_USER,
};
use ::windows::Win32::Storage::FileSystem::{
    GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
};
use ::windows::Win32::System::JobObjects::{
    CreateJobObjectW, JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_BASIC_UI_RESTRICTIONS,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_LIMIT_PROCESS_TIME, JOB_OBJECT_UILIMIT_DESKTOP,
    JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS,
    JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD,
    JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
};
use ::windows::Win32::System::Pipes::CreatePipe;
use ::windows::Win32::System::Threading::*;
use tokio::sync::mpsc;

use crate::{Confiner, Limits, Raw, SandboxError, Spec};

/// Entries one grant walk may visit (a private Python copy holds at most
/// 20,000 files).
const MAX_WALK: usize = 32_768;
/// How long a killed process may take to be gone.
const SETTLE: Duration = Duration::from_millis(500);
/// How long output may keep arriving after the process exited.
const DRAIN_GRACE: Duration = Duration::from_secs(1);
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
/// `access_mode` of the grant handle: READ_CONTROL | WRITE_DAC | WRITE_OWNER |
/// FILE_READ_ATTRIBUTES (SetSecurityInfo reads the current descriptor).
const GRANT_ACCESS: u32 = 0x000e_0080;
/// `custom_flags`: FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT.
const NO_FOLLOW: u32 = 0x0220_0000;

/// Profile names of runs that started in tests, so a test can prove each
/// profile is gone afterwards.
#[cfg(test)]
static USED_PROFILES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Runs a program confined in an AppContainer inside a Job Object.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsConfiner;

impl Confiner for WindowsConfiner {
    fn run<'a>(
        &'a self,
        spec: Spec,
    ) -> Pin<Box<dyn Future<Output = Result<Raw, SandboxError>> + Send + 'a>> {
        Box::pin(async move {
            let limits = spec.limits.checked();
            // Granting walks files and starts the process: off the async threads.
            let running = tokio::task::spawn_blocking(move || start(&spec))
                .await
                .map_err(|_| SandboxError::Launch)??;
            monitor(running, limits).await
        })
    }
}

fn wide(value: &OsStr) -> Result<Vec<u16>, SandboxError> {
    let mut wide: Vec<u16> = value.encode_wide().collect();
    if wide.contains(&0) {
        return Err(SandboxError::Launch);
    }
    wide.push(0);
    Ok(wide)
}

fn handle(owned: &OwnedHandle) -> HANDLE {
    HANDLE(owned.as_raw_handle())
}

fn sid_string(sid: PSID) -> Result<String, SandboxError> {
    let mut text = PWSTR::null();
    // SAFETY: `sid` is a valid SID owned by the caller; the string is freed below.
    unsafe { ConvertSidToStringSidW(sid, &mut text) }.map_err(|_| SandboxError::Io)?;
    // SAFETY: on success `text` is a NUL-terminated string from the system.
    let result = unsafe { text.to_string() }.map_err(|_| SandboxError::Io);
    // SAFETY: the buffer came from ConvertSidToStringSidW and is freed once.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    result
}

/// The SID of the user running Zephium, as text.
fn owner_sid() -> Result<String, SandboxError> {
    let mut raw = HANDLE::default();
    // SAFETY: the current process pseudo-handle and a valid out pointer.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) }
        .map_err(|_| SandboxError::Io)?;
    // SAFETY: `raw` is a fresh handle this function exclusively owns.
    let token = unsafe { OwnedHandle::from_raw_handle(raw.0) };
    let mut buffer = [0usize; 128];
    let mut length = 0;
    // SAFETY: the buffer and its size describe the same writable allocation.
    unsafe {
        GetTokenInformation(
            handle(&token),
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut length,
        )
    }
    .map_err(|_| SandboxError::Io)?;
    if length < size_of::<TOKEN_USER>() as u32 || length as usize > size_of_val(&buffer) {
        return Err(SandboxError::Io);
    }
    // SAFETY: the buffer was filled with a TOKEN_USER of at least that length.
    sid_string(unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid })
}

/// 16 hex digits that make a profile name unique. Not a secret.
fn random_hex() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default(),
    );
    hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    hasher.write_u32(std::process::id());
    format!("{:016x}", hasher.finish())
}

/// A fresh AppContainer profile with no capabilities, deleted on drop.
struct Profile {
    name: Vec<u16>,
    text: String,
    sid: Vec<usize>,
}

impl Profile {
    fn create() -> Result<Self, SandboxError> {
        let text = format!("Zephium.Sandbox.{}", random_hex());
        let name = wide(OsStr::new(&text))?;
        // SAFETY: `name` is NUL-terminated and outlives the call; no capabilities.
        let sid = unsafe {
            CreateAppContainerProfile(
                PCWSTR(name.as_ptr()),
                PCWSTR(name.as_ptr()),
                PCWSTR(name.as_ptr()),
                None,
            )
        }
        .map_err(|_| SandboxError::Unavailable)?;
        // From here the profile exists: `Self` (or the error path) deletes it.
        // SAFETY: `sid` was just returned by the system.
        let length = unsafe { GetLengthSid(sid) } as usize;
        let mut storage = vec![0usize; length.div_ceil(size_of::<usize>()).max(1)];
        let copied = if (8..=128).contains(&length) {
            // SAFETY: `storage` holds at least `length` bytes.
            unsafe { CopySid(length as u32, PSID(storage.as_mut_ptr().cast()), sid) }.is_ok()
        } else {
            false
        };
        // SAFETY: the SID came from CreateAppContainerProfile and is freed once.
        unsafe { FreeSid(sid) };
        let profile = Self {
            name,
            text,
            sid: storage,
        };
        if !copied {
            return Err(SandboxError::Unavailable); // drop deletes the profile
        }
        #[cfg(test)]
        if let Ok(mut used) = USED_PROFILES.lock() {
            used.push(profile.text.clone());
        }
        Ok(profile)
    }

    fn psid(&self) -> PSID {
        PSID(self.sid.as_ptr().cast_mut().cast())
    }

    fn package(&self) -> Result<String, SandboxError> {
        sid_string(self.psid())
    }

    /// Valid only while `self` lives and does not move.
    fn capabilities(&self) -> SECURITY_CAPABILITIES {
        SECURITY_CAPABILITIES {
            AppContainerSid: self.psid(),
            Capabilities: std::ptr::null_mut(),
            CapabilityCount: 0,
            Reserved: 0,
        }
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        // SAFETY: `name` is NUL-terminated.
        unsafe {
            let _ = DeleteAppContainerProfile(PCWSTR(self.name.as_ptr()));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    /// Work and temporary folders: read, write, execute, delete.
    ReadWrite,
    /// The runtime: read and execute only.
    ReadExecute,
}

fn assign_security(file: &fs::File, descriptor: PSECURITY_DESCRIPTOR) -> Result<(), SandboxError> {
    let mut present = BOOL::default();
    let mut defaulted = BOOL::default();
    let mut dacl = std::ptr::null_mut();
    let mut sacl = std::ptr::null_mut();
    // SAFETY: `descriptor` is a valid self-relative descriptor from the system.
    unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted) }
        .map_err(|_| SandboxError::Io)?;
    if !present.as_bool() || dacl.is_null() {
        return Err(SandboxError::Io);
    }
    // SAFETY: as above.
    unsafe { GetSecurityDescriptorSacl(descriptor, &mut present, &mut sacl, &mut defaulted) }
        .map_err(|_| SandboxError::Io)?;
    if !present.as_bool() || sacl.is_null() {
        return Err(SandboxError::Io);
    }
    // SAFETY: the handle is open with WRITE_DAC and WRITE_OWNER, and both ACL
    // pointers point into `descriptor`, which outlives the call.
    unsafe {
        SetSecurityInfo(
            HANDLE(file.as_raw_handle()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION
                | PROTECTED_DACL_SECURITY_INFORMATION
                | LABEL_SECURITY_INFORMATION,
            None,
            None,
            Some(dacl),
            Some(sacl),
        )
    }
    .ok()
    .map_err(|_| SandboxError::Io)
}

fn link_count(file: &fs::File) -> Option<u32> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open and `info` is a valid out structure.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.ok()?;
    Some(info.nNumberOfLinks)
}

/// Gives the package the access on `root` and everything under it.
///
/// Every entry is opened exclusively and without following a link, and its
/// ACL is replaced through that very handle, so a link can never redirect a
/// grant. In `scrub` trees (the chat's own folders, which its script may have
/// written to) a link or an extra hard link is removed instead of failing;
/// elsewhere it is an error.
fn grant_tree(
    profile: &Profile,
    owner: &str,
    root: &Path,
    access: Access,
    scrub: bool,
    walked: &mut usize,
) -> Result<(), SandboxError> {
    let package = profile.package()?;
    let rights = match access {
        Access::ReadWrite => "FRFWFXSD",
        Access::ReadExecute => "GRGX",
    };
    let sddl = wide(OsStr::new(&format!(
        "D:P(A;OICI;FA;;;{owner})(A;OICI;FA;;;SY)(A;OICI;{rights};;;{package})S:(ML;OICI;NW;;;LW)"
    )))?;
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        *walked += 1;
        if *walked > MAX_WALK {
            return Err(SandboxError::Io);
        }
        let metadata = fs::symlink_metadata(&path).map_err(|_| SandboxError::Io)?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            if scrub && path != root {
                remove_link(&path);
                continue;
            }
            return Err(SandboxError::Io);
        }
        let file = fs::OpenOptions::new()
            .access_mode(GRANT_ACCESS)
            .share_mode(0)
            .custom_flags(NO_FOLLOW)
            .open(&path)
            .map_err(|_| SandboxError::Io)?;
        let opened = file.metadata().map_err(|_| SandboxError::Io)?;
        if opened.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(SandboxError::Io);
        }
        if !opened.is_dir() {
            if !opened.is_file() {
                return Err(SandboxError::Io);
            }
            // A second name for the same file could delegate access to an
            // inode outside the granted folders.
            if link_count(&file) != Some(1) {
                if scrub && path != root {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    continue;
                }
                return Err(SandboxError::Io);
            }
        }
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` is a NUL-terminated string; the descriptor is freed below.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(|_| SandboxError::Io)?;
        let assigned = assign_security(&file, descriptor);
        // SAFETY: allocated by the call above, freed once.
        unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
        assigned?;
        let is_dir = opened.is_dir();
        drop(file);
        if is_dir {
            for entry in fs::read_dir(&path).map_err(|_| SandboxError::Io)? {
                pending.push(entry.map_err(|_| SandboxError::Io)?.path());
            }
        }
    }
    Ok(())
}

/// Removes a link itself, never what it points to.
fn remove_link(path: &Path) {
    if fs::remove_dir(path).is_err() {
        let _ = fs::remove_file(path);
    }
}

/// A Job Object that ends everything in it when stopped or dropped.
struct Job(OwnedHandle);

impl Job {
    fn new(limits: &Limits) -> Result<Self, SandboxError> {
        // SAFETY: an unnamed job with default security; the handle is owned below.
        let raw =
            unsafe { CreateJobObjectW(None, PCWSTR::null()) }.map_err(|_| SandboxError::Launch)?;
        // SAFETY: a fresh handle this function exclusively owns.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(raw.0) });
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_PROCESS_MEMORY
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_PROCESS_TIME
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        info.BasicLimitInformation.ActiveProcessLimit = 1;
        // 100 ns units.
        info.BasicLimitInformation.PerProcessUserTimeLimit =
            i64::try_from(limits.cpu_seconds.saturating_mul(10_000_000)).unwrap_or(i64::MAX);
        info.ProcessMemoryLimit = usize::try_from(limits.memory_bytes).unwrap_or(usize::MAX);
        // SAFETY: pointer and size describe `info`, which outlives the call.
        unsafe {
            SetInformationJobObject(
                handle(&job.0),
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&info) as u32,
            )
        }
        .map_err(|_| SandboxError::Launch)?;
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: JOB_OBJECT_UILIMIT_DESKTOP
                | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
                | JOB_OBJECT_UILIMIT_GLOBALATOMS
                | JOB_OBJECT_UILIMIT_HANDLES
                | JOB_OBJECT_UILIMIT_READCLIPBOARD
                | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
                | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
                | JOB_OBJECT_UILIMIT_EXITWINDOWS,
        };
        // SAFETY: as above.
        unsafe {
            SetInformationJobObject(
                handle(&job.0),
                JobObjectBasicUIRestrictions,
                (&ui as *const JOBOBJECT_BASIC_UI_RESTRICTIONS).cast(),
                size_of_val(&ui) as u32,
            )
        }
        .map_err(|_| SandboxError::Launch)?;
        Ok(job)
    }

    fn raw(&self) -> HANDLE {
        handle(&self.0)
    }

    fn stop(&self) {
        // SAFETY: the job handle is owned and open.
        unsafe {
            let _ = TerminateJobObject(self.raw(), 1);
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop();
    }
}

fn pipe() -> Result<(OwnedHandle, OwnedHandle), SandboxError> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        bInheritHandle: true.into(),
        ..Default::default()
    };
    let mut read = HANDLE::default();
    let mut write = HANDLE::default();
    // SAFETY: pointers refer to live output handles and attributes.
    unsafe {
        CreatePipe(&mut read, &mut write, Some(&attributes), 16 * 1024)
            .map_err(|_| SandboxError::Launch)?;
        Ok((
            OwnedHandle::from_raw_handle(read.0),
            OwnedHandle::from_raw_handle(write.0),
        ))
    }
}

struct Attributes {
    _storage: Vec<usize>,
    list: LPPROC_THREAD_ATTRIBUTE_LIST,
}

impl Attributes {
    fn new(count: u32) -> Result<Self, SandboxError> {
        let mut bytes = 0;
        // SAFETY: the first call only asks for the required size.
        unsafe {
            let _ = InitializeProcThreadAttributeList(None, count, None, &mut bytes);
        }
        if bytes == 0 || bytes > 64 * 1024 {
            return Err(SandboxError::Launch);
        }
        let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
        // SAFETY: a stable, aligned allocation of at least `bytes`.
        unsafe { InitializeProcThreadAttributeList(Some(list), count, None, &mut bytes) }
            .map_err(|_| SandboxError::Launch)?;
        Ok(Self {
            _storage: storage,
            list,
        })
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: the list is initialised and still backed by `_storage`.
        unsafe { DeleteProcThreadAttributeList(self.list) };
    }
}

fn command_line(program: &OsStr, arguments: &[OsString]) -> Result<Vec<u16>, SandboxError> {
    let mut line = Vec::new();
    for value in std::iter::once(program).chain(arguments.iter().map(OsString::as_os_str)) {
        if !line.is_empty() {
            line.push(u16::from(b' '));
        }
        line.push(u16::from(b'"'));
        let mut slashes = 0usize;
        for unit in value.encode_wide() {
            if unit == 0 {
                return Err(SandboxError::Launch);
            }
            if unit == u16::from(b'\\') {
                slashes += 1;
                continue;
            }
            let backslashes = if unit == u16::from(b'"') {
                slashes * 2 + 1
            } else {
                slashes
            };
            line.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes));
            slashes = 0;
            line.push(unit);
        }
        line.extend(std::iter::repeat_n(u16::from(b'\\'), slashes * 2));
        line.push(u16::from(b'"'));
    }
    if line.len() >= 32_767 {
        return Err(SandboxError::Launch);
    }
    line.push(0);
    Ok(line)
}

/// The only environment the program gets.
fn environment(tmp: &Path) -> Result<Vec<u16>, SandboxError> {
    let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut env: Vec<(OsString, OsString)> = vec![
        ("SystemRoot".into(), system_root),
        ("TEMP".into(), tmp.as_os_str().to_owned()),
        ("TMP".into(), tmp.as_os_str().to_owned()),
        // Windows refuses to create an AppContainer process (error 203, "the
        // environment option was not found") without this one; it points at
        // the private temporary folder.
        ("LOCALAPPDATA".into(), tmp.as_os_str().to_owned()),
        ("PYTHONIOENCODING".into(), "utf-8".into()),
        ("PYTHONDONTWRITEBYTECODE".into(), "1".into()),
    ];
    env.sort_by_key(|(key, _)| key.to_string_lossy().to_ascii_uppercase());
    let mut block = Vec::new();
    for (key, value) in env {
        let mut entry = key;
        entry.push("=");
        entry.push(value);
        block.extend(wide(&entry)?);
    }
    block.push(0);
    Ok(block)
}

/// Fails unless the suspended process really holds the profile's token.
fn verify_confined_token(
    process: HANDLE,
    capabilities: &SECURITY_CAPABILITIES,
) -> Result<(), SandboxError> {
    let mut raw = HANDLE::default();
    // SAFETY: `process` is the live child's handle, borrowed for this call.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw) }
        .map_err(|_| SandboxError::Launch)?;
    // SAFETY: a fresh handle this function exclusively owns.
    let token = unsafe { OwnedHandle::from_raw_handle(raw.0) };
    for class in [TokenIsAppContainer] {
        let mut value = 0u32;
        let mut length = 0;
        // SAFETY: the buffer is a u32 and its size says so.
        unsafe {
            GetTokenInformation(
                handle(&token),
                class,
                Some((&raw mut value).cast()),
                size_of::<u32>() as u32,
                &mut length,
            )
        }
        .map_err(|_| SandboxError::Launch)?;
        if length != size_of::<u32>() as u32 || value != 1 {
            return Err(SandboxError::Launch);
        }
    }
    let mut buffer = [0usize; 128];
    let mut length = 0;
    // SAFETY: the buffer and its size describe the same writable allocation.
    unsafe {
        GetTokenInformation(
            handle(&token),
            TokenAppContainerSid,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut length,
        )
    }
    .map_err(|_| SandboxError::Launch)?;
    if length < size_of::<TOKEN_APPCONTAINER_INFORMATION>() as u32
        || length as usize > size_of_val(&buffer)
    {
        return Err(SandboxError::Launch);
    }
    // SAFETY: the buffer holds a TOKEN_APPCONTAINER_INFORMATION of that length.
    let info = unsafe { &*buffer.as_ptr().cast::<TOKEN_APPCONTAINER_INFORMATION>() };
    // SAFETY: both SIDs are valid for the call.
    unsafe { EqualSid(info.TokenAppContainer, capabilities.AppContainerSid) }
        .map_err(|_| SandboxError::Launch)?;
    // The less privileged AppContainer has no "ALL APPLICATION PACKAGES"
    // group (S-1-15-2-1), so it cannot read what is granted to every package.
    // (`TokenIsLessPrivilegedAppContainer` is not answered on this Windows,
    // so the groups themselves are read.)
    let mut groups = [0usize; 1024];
    let mut length = 0;
    // SAFETY: the buffer and its size describe the same writable allocation.
    unsafe {
        GetTokenInformation(
            handle(&token),
            TokenGroups,
            Some(groups.as_mut_ptr().cast()),
            size_of_val(&groups) as u32,
            &mut length,
        )
    }
    .map_err(|_| SandboxError::Launch)?;
    if (length as usize) < size_of::<u32>() || length as usize > size_of_val(&groups) {
        return Err(SandboxError::Launch);
    }
    // SAFETY: the buffer starts with a TOKEN_GROUPS the system just wrote.
    let header = unsafe { &*groups.as_ptr().cast::<TOKEN_GROUPS>() };
    let count = header.GroupCount as usize;
    let needed = size_of::<u32>() + count * size_of::<SID_AND_ATTRIBUTES>() + size_of::<usize>();
    if count > 256 || needed > length as usize + size_of::<usize>() * 2 {
        return Err(SandboxError::Launch);
    }
    // SAFETY: `count` entries follow the header inside the buffer (checked).
    let entries = unsafe { std::slice::from_raw_parts(header.Groups.as_ptr(), count) };
    for entry in entries {
        if sid_string(entry.Sid)? == "S-1-15-2-1" {
            return Err(SandboxError::Launch);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stream {
    Out,
    Err,
}

/// A started, confined, running process and everything that must outlive it.
struct Running {
    process: OwnedHandle,
    job: Job,
    output: mpsc::Receiver<(Stream, Result<Vec<u8>, ()>)>,
    /// Dropped last: the profile is deleted after the process is gone.
    _profile: Profile,
}

impl Running {
    /// `None` while the process runs, its exit code once it ended.
    fn status(&self) -> Result<Option<i32>, SandboxError> {
        // SAFETY: the process handle is owned and open.
        match unsafe { WaitForSingleObject(handle(&self.process), 0) } {
            WAIT_TIMEOUT => Ok(None),
            WAIT_OBJECT_0 => {
                let mut code = 0;
                // SAFETY: as above.
                unsafe { GetExitCodeProcess(handle(&self.process), &mut code) }
                    .map_err(|_| SandboxError::Io)?;
                Ok(Some(code as i32))
            }
            _ => Err(SandboxError::Io),
        }
    }

    /// Kills the job and waits (at most [`SETTLE`]) until the process is gone.
    fn kill(&self) -> bool {
        self.job.stop();
        // SAFETY: the process handle is owned and open.
        let waited =
            unsafe { WaitForSingleObject(handle(&self.process), SETTLE.as_millis() as u32) };
        waited == WAIT_OBJECT_0
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Also on a dropped future: nothing outlives the run.
        self.kill();
    }
}

fn spawn_reader(
    read: OwnedHandle,
    which: Stream,
    sender: mpsc::Sender<(Stream, Result<Vec<u8>, ()>)>,
) {
    let spawned = std::thread::Builder::new()
        .name("sandbox-output".into())
        .spawn(move || {
            let mut pipe = fs::File::from(read);
            let mut bytes = [0u8; 8192];
            loop {
                match pipe.read(&mut bytes) {
                    Ok(0) => break,
                    Ok(count) => {
                        if sender
                            .blocking_send((which, Ok(bytes[..count].to_vec())))
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(_) => {
                        let _ = sender.blocking_send((which, Err(())));
                        break;
                    }
                }
            }
        });
    // A reader that cannot start leaves its pipe unread; the run then ends at
    // its wall time, never unconfined.
    drop(spawned);
}

/// Grants, creates the process suspended, verifies its token, starts it.
fn start(spec: &Spec) -> Result<Running, SandboxError> {
    let limits = spec.limits.checked();
    if !spec.program.is_absolute() || !spec.work.is_absolute() || !spec.tmp.is_absolute() {
        return Err(SandboxError::Launch);
    }
    let profile = Profile::create()?;
    let owner = owner_sid()?;
    let mut walked = 0usize;
    grant_tree(
        &profile,
        &owner,
        &spec.work,
        Access::ReadWrite,
        true,
        &mut walked,
    )?;
    grant_tree(
        &profile,
        &owner,
        &spec.tmp,
        Access::ReadWrite,
        true,
        &mut walked,
    )?;
    if let Some(runtime) = &spec.runtime {
        grant_tree(
            &profile,
            &owner,
            runtime,
            Access::ReadExecute,
            false,
            &mut walked,
        )?;
    }
    let program_folder = spec.program.parent().ok_or(SandboxError::Launch)?;
    if !spec
        .runtime
        .as_ref()
        .is_some_and(|runtime| program_folder.starts_with(runtime))
    {
        grant_tree(
            &profile,
            &owner,
            program_folder,
            Access::ReadExecute,
            false,
            &mut walked,
        )?;
    }

    let application = wide(spec.program.as_os_str())?;
    let mut line = command_line(spec.program.as_os_str(), &spec.args)?;
    let cwd = wide(spec.work.as_os_str())?;
    let env = environment(&spec.tmp)?;
    let job = Job::new(&limits)?;

    let (out_read, out_write) = pipe()?;
    let (err_read, err_write) = pipe()?;
    let (stdin_read, stdin_write) = pipe()?;
    // Stdin is closed at once: the program reads end-of-file.
    drop(stdin_write);
    for read in [&out_read, &err_read] {
        // SAFETY: the handle is open; only the child's ends may be inherited.
        unsafe { SetHandleInformation(handle(read), HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)) }
            .map_err(|_| SandboxError::Launch)?;
    }

    let capabilities = profile.capabilities();
    let attributes = Attributes::new(4)?;
    let inherited = [handle(&out_write), handle(&err_write), handle(&stdin_read)];
    let assigned = [job.raw()];
    let opt_out: u32 = 1; // PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT
                          // SAFETY: the arrays, `capabilities`, `opt_out` and the attribute storage
                          // all live until CreateProcessW returns; the job is assigned before the
                          // process executes anything and only the three stdio handles inherit.
    unsafe {
        UpdateProcThreadAttribute(
            attributes.list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            Some(inherited.as_ptr().cast()),
            size_of_val(&inherited),
            None,
            None,
        )
        .map_err(|_| SandboxError::Launch)?;
        UpdateProcThreadAttribute(
            attributes.list,
            0,
            PROC_THREAD_ATTRIBUTE_JOB_LIST as usize,
            Some(assigned.as_ptr().cast()),
            size_of_val(&assigned),
            None,
            None,
        )
        .map_err(|_| SandboxError::Launch)?;
        UpdateProcThreadAttribute(
            attributes.list,
            0,
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
            Some((&capabilities as *const SECURITY_CAPABILITIES).cast()),
            size_of::<SECURITY_CAPABILITIES>(),
            None,
            None,
        )
        .map_err(|_| SandboxError::Launch)?;
        UpdateProcThreadAttribute(
            attributes.list,
            0,
            PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY as usize,
            Some((&raw const opt_out).cast()),
            size_of::<u32>(),
            None,
            None,
        )
        .map_err(|_| SandboxError::Launch)?;
    }
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = handle(&stdin_read);
    startup.StartupInfo.hStdOutput = handle(&out_write);
    startup.StartupInfo.hStdError = handle(&err_write);
    startup.lpAttributeList = attributes.list;
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: every pointer refers to a live, NUL-terminated or sized buffer.
    unsafe {
        CreateProcessW(
            PCWSTR(application.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_NO_WINDOW
                | CREATE_UNICODE_ENVIRONMENT
                | EXTENDED_STARTUPINFO_PRESENT
                | CREATE_SUSPENDED,
            Some(env.as_ptr().cast()),
            PCWSTR(cwd.as_ptr()),
            &startup.StartupInfo,
            &mut process,
        )
        .map_err(|_| SandboxError::Launch)?;
    }
    // SAFETY: fresh handles this function exclusively owns.
    let process_handle = unsafe { OwnedHandle::from_raw_handle(process.hProcess.0) };
    let thread = unsafe { OwnedHandle::from_raw_handle(process.hThread.0) };
    // From here the process exists (suspended, in the job): a failure below
    // drops `running`, which kills it.
    let (sender, output) = mpsc::channel(16);
    let running = Running {
        process: process_handle,
        job,
        output,
        _profile: profile,
    };
    verify_confined_token(handle(&running.process), &capabilities)?;
    // SAFETY: the thread handle is the new process's only thread.
    if unsafe { ResumeThread(handle(&thread)) } == u32::MAX {
        return Err(SandboxError::Launch);
    }
    drop(thread);
    // Our copies of the child's ends must close, or the readers never see EOF.
    drop(out_write);
    drop(err_write);
    drop(stdin_read);
    spawn_reader(out_read, Stream::Out, sender.clone());
    spawn_reader(err_read, Stream::Err, sender);
    Ok(running)
}

/// Appends `chunk` up to `cap` bytes in total; true when something was cut.
fn append_capped(into: &mut Vec<u8>, chunk: &[u8], cap: usize) -> bool {
    let room = cap.saturating_sub(into.len());
    into.extend_from_slice(&chunk[..chunk.len().min(room)]);
    chunk.len() > room
}

/// Reads the output, enforces the wall time and the output caps, and settles.
async fn monitor(mut running: Running, limits: Limits) -> Result<Raw, SandboxError> {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut cut = false;
    let mut timed_out = false;
    let mut exit: Option<i32> = None;
    let mut exited_at: Option<Instant> = None;
    let mut drained = false;
    let deadline = tokio::time::sleep(limits.wall);
    tokio::pin!(deadline);
    let mut tick = tokio::time::interval(Duration::from_millis(10));
    let mut stopped = false;
    loop {
        tokio::select! {
            message = running.output.recv(), if !drained => match message {
                Some((Stream::Out, Ok(bytes))) => {
                    cut |= append_capped(&mut stdout, &bytes, limits.max_stdout);
                }
                Some((Stream::Err, Ok(bytes))) => {
                    cut |= append_capped(&mut stderr, &bytes, limits.max_stderr);
                }
                Some((_, Err(()))) => {
                    // A pipe that cannot be read ends the run.
                    stopped = true;
                }
                None => drained = true,
            },
            () = &mut deadline, if exit.is_none() => {
                timed_out = true;
                stopped = true;
            }
            _ = tick.tick() => {
                if exit.is_none() {
                    exit = running.status()?;
                    if exit.is_some() {
                        exited_at = Some(Instant::now());
                    }
                }
            }
        }
        if cut {
            stopped = true;
        }
        if stopped {
            break;
        }
        if exit.is_some() && (drained || exited_at.is_some_and(|at| at.elapsed() > DRAIN_GRACE)) {
            break;
        }
    }
    if stopped {
        let settled = running.kill();
        // Whatever the program printed before it was stopped is still kept.
        while let Ok((which, chunk)) = running.output.try_recv() {
            if let Ok(bytes) = chunk {
                match which {
                    Stream::Out => cut |= append_capped(&mut stdout, &bytes, limits.max_stdout),
                    Stream::Err => cut |= append_capped(&mut stderr, &bytes, limits.max_stderr),
                }
            }
        }
        if !settled {
            return Err(SandboxError::Timeout);
        }
        exit = None;
    }
    Ok(Raw {
        exit_code: exit,
        stdout,
        stderr,
        timed_out,
        stdout_cut: cut,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};

    /// Confined runs are serialised: each starts a process and a profile, and
    /// the profile checks must not see another test's live profile.
    static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// The program the confined tests run is this test executable itself,
    /// started with only this test selected. It reads its mode from
    /// `mode.txt` and its argument from `arg.txt` in its work folder and
    /// prints its result between `<<<` and `>>>`.
    #[test]
    #[ignore = "Runs only as the confined child of the native tests below"]
    fn fixture_child() {
        let Ok(mode) = fs::read_to_string("mode.txt") else {
            return;
        };
        let arg = fs::read_to_string("arg.txt").unwrap_or_default();
        let ok_or_err = |ok: bool| {
            if ok {
                "OK".to_owned()
            } else {
                "ERR".to_owned()
            }
        };
        let result = match mode.trim() {
            "hello" => "hello".to_owned(),
            "read" => fs::read_to_string(&arg).unwrap_or_else(|_| "ERR".to_owned()),
            "write" => ok_or_err(fs::write(&arg, "x").is_ok()),
            "connect" => {
                // Inside the AppContainer even starting Winsock can fail, and
                // std panics then: that is a refusal too, told apart as
                // `ERR-INIT`.
                let attempt = std::panic::catch_unwind(|| {
                    arg.parse()
                        .ok()
                        .and_then(|addr| {
                            TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok()
                        })
                        .is_some()
                });
                match attempt {
                    Ok(true) => "OK".to_owned(),
                    Ok(false) => "ERR".to_owned(),
                    Err(_) => "ERR-INIT".to_owned(),
                }
            }
            "spawn" => ok_or_err(
                std::process::Command::new("cmd.exe")
                    .args(["/c", "exit", "0"])
                    .status()
                    .is_ok_and(|status| status.success()),
            ),
            "spawn_self" => ok_or_err(
                std::env::current_exe()
                    .ok()
                    .and_then(|exe| std::process::Command::new(exe).arg("--list").output().ok())
                    .is_some_and(|output| output.status.success()),
            ),
            "spin" => {
                let _ = fs::write("pid.txt", std::process::id().to_string());
                loop {
                    std::hint::spin_loop();
                }
            }
            "alloc" => {
                let mut block = vec![0u8; 1 << 30];
                for at in (0..block.len()).step_by(4096) {
                    block[at] = 1;
                }
                std::hint::black_box(&block);
                "OK".to_owned()
            }
            "flood" => {
                let chunk = vec![b'a'; 64 * 1024];
                let mut out = std::io::stdout();
                for _ in 0..160 {
                    if out.write_all(&chunk).is_err() {
                        break;
                    }
                }
                "flooded".to_owned()
            }
            "env" => {
                let mut names: Vec<String> = std::env::vars_os()
                    .map(|(name, _)| name.to_string_lossy().into_owned())
                    .collect();
                names.sort();
                names.join(",")
            }
            _ => "ERR".to_owned(),
        };
        println!("<<<{result}>>>");
    }

    struct Fixture {
        _base: tempfile::TempDir,
        work: PathBuf,
        tmp: PathBuf,
        runtime: PathBuf,
        exe: PathBuf,
    }

    impl Fixture {
        fn new(mode: &str, arg: &str) -> Self {
            let base = tempfile::Builder::new()
                .prefix("zephium-sandbox-test-")
                .tempdir()
                .expect("tempdir");
            let work = base.path().join("work");
            let tmp = base.path().join("tmp");
            let runtime = base.path().join("runtime");
            for dir in [&work, &tmp, &runtime] {
                fs::create_dir_all(dir).expect("create folder");
            }
            let exe = runtime.join("fixture.exe");
            fs::copy(std::env::current_exe().expect("current exe"), &exe).expect("copy exe");
            fs::write(work.join("mode.txt"), mode).expect("mode");
            fs::write(work.join("arg.txt"), arg).expect("arg");
            Self {
                _base: base,
                work,
                tmp,
                runtime,
                exe,
            }
        }

        fn spec(&self, limits: Limits) -> Spec {
            Spec {
                program: self.exe.clone(),
                args: [
                    "--exact",
                    "windows::tests::fixture_child",
                    "--ignored",
                    "--nocapture",
                    "--test-threads=1",
                ]
                .iter()
                .map(OsString::from)
                .collect(),
                work: self.work.clone(),
                tmp: self.tmp.clone(),
                runtime: Some(self.runtime.clone()),
                limits,
            }
        }
    }

    /// The text between `<<<` and `>>>` in the program's output.
    fn marked(raw: &Raw) -> Option<String> {
        let text = String::from_utf8_lossy(&raw.stdout);
        let start = text.find("<<<")? + 3;
        let end = text[start..].find(">>>")? + start;
        Some(text[start..end].to_owned())
    }

    /// Fails unless every profile created since `before` can be created again
    /// (so it was deleted), and removes the probe.
    fn assert_profiles_gone(before: usize) {
        let used: Vec<String> = USED_PROFILES.lock().expect("profiles").clone();
        assert!(used.len() > before, "the run created a profile");
        for text in &used[before..] {
            let name = wide(OsStr::new(text)).expect("wide");
            // SAFETY: `name` is NUL-terminated and outlives the call.
            let sid = unsafe {
                CreateAppContainerProfile(
                    PCWSTR(name.as_ptr()),
                    PCWSTR(name.as_ptr()),
                    PCWSTR(name.as_ptr()),
                    None,
                )
            }
            .unwrap_or_else(|_| panic!("profile {text} still exists after the run"));
            // SAFETY: from CreateAppContainerProfile; freed and deleted once.
            unsafe {
                FreeSid(sid);
                let _ = DeleteAppContainerProfile(PCWSTR(name.as_ptr()));
            }
        }
    }

    /// Runs one fixture mode confined; a missing profile fails the test.
    async fn run_fixture(mode: &str, arg: &str, limits: Limits) -> (Fixture, Raw) {
        let _serial = SERIAL.lock().await;
        let fixture = Fixture::new(mode, arg);
        let before = USED_PROFILES.lock().expect("profiles").len();
        let raw = WindowsConfiner
            .run(fixture.spec(limits))
            .await
            .expect("the confined run must start: a broken sandbox must fail, not skip");
        assert_profiles_gone(before);
        (fixture, raw)
    }

    fn short() -> Limits {
        Limits {
            wall: Duration::from_secs(10),
            ..Limits::default()
        }
    }

    fn process_is_gone(pid: u32) -> bool {
        // SAFETY: opening a process by id to wait on it; never signalled.
        match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
            Err(_) => true,
            Ok(raw) => {
                // SAFETY: a fresh handle this function exclusively owns.
                let owned = unsafe { OwnedHandle::from_raw_handle(raw.0) };
                // SAFETY: the handle is open.
                let waited = unsafe { WaitForSingleObject(handle(&owned), 2000) };
                waited == WAIT_OBJECT_0
            }
        }
    }

    fn canary_dir() -> (tempfile::TempDir, PathBuf, String) {
        let dir = tempfile::Builder::new()
            .prefix("zephium-sandbox-outside-")
            .tempdir()
            .expect("outside dir");
        let secret = format!("CANARY-{}", random_hex());
        let file = dir.path().join("canary.txt");
        fs::write(&file, &secret).expect("canary");
        (dir, file, secret)
    }

    fn assert_no_secret(raw: &Raw, secret: &str) {
        assert!(!String::from_utf8_lossy(&raw.stdout).contains(secret));
        assert!(!String::from_utf8_lossy(&raw.stderr).contains(secret));
    }

    fn make_junction(link: &Path, target: &Path) -> bool {
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .is_ok_and(|output| output.status.success())
    }

    #[tokio::test]
    async fn hello_runs_confined_and_prints() {
        let (_f, raw) = run_fixture("hello", "", short()).await;
        assert_eq!(marked(&raw).as_deref(), Some("hello"), "{raw:?}");
        assert_eq!(raw.exit_code, Some(0));
        assert!(!raw.timed_out && !raw.stdout_cut);
    }

    #[tokio::test]
    async fn writing_inside_work_succeeds() {
        let (f, raw) = run_fixture("write", "out.txt", short()).await;
        assert_eq!(marked(&raw).as_deref(), Some("OK"), "{raw:?}");
        assert_eq!(
            fs::read_to_string(f.work.join("out.txt")).expect("file"),
            "x"
        );
    }

    #[tokio::test]
    async fn a_file_from_an_earlier_run_stays_usable_in_the_next_run() {
        let _serial = SERIAL.lock().await;
        let f = Fixture::new("write", "kept.txt");
        let first = WindowsConfiner.run(f.spec(short())).await.expect("first");
        assert_eq!(marked(&first).as_deref(), Some("OK"), "{first:?}");
        fs::write(f.work.join("mode.txt"), "read").expect("mode");
        fs::write(f.work.join("arg.txt"), "kept.txt").expect("arg");
        // A different profile (and SID) reads what the earlier run wrote.
        let second = WindowsConfiner.run(f.spec(short())).await.expect("second");
        assert_eq!(marked(&second).as_deref(), Some("x"), "{second:?}");
    }

    #[tokio::test]
    async fn reading_a_file_outside_the_grants_is_refused() {
        let (_dir, file, secret) = canary_dir();
        let (_f, raw) = run_fixture("read", &file.to_string_lossy(), short()).await;
        assert_eq!(marked(&raw).as_deref(), Some("ERR"), "{raw:?}");
        assert_no_secret(&raw, &secret);
    }

    #[tokio::test]
    async fn writing_outside_the_grants_is_refused() {
        let (dir, _file, _secret) = canary_dir();
        let target = dir.path().join("planted.txt");
        let (_f, raw) = run_fixture("write", &target.to_string_lossy(), short()).await;
        assert_eq!(marked(&raw).as_deref(), Some("ERR"), "{raw:?}");
        assert!(!target.exists(), "the confined program must not create it");
    }

    #[tokio::test]
    async fn the_persons_home_folder_is_not_readable() {
        struct Remove(PathBuf);
        impl Drop for Remove {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let home = PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE"));
        let secret = format!("HOME-CANARY-{}", random_hex());
        let file = home.join(format!("zephium-sandbox-canary-{}.txt", random_hex()));
        fs::write(&file, &secret).expect("canary in home");
        let _remove = Remove(file.clone());
        let (_f, raw) = run_fixture("read", &file.to_string_lossy(), short()).await;
        assert_eq!(marked(&raw).as_deref(), Some("ERR"), "{raw:?}");
        assert_no_secret(&raw, &secret);
    }

    #[tokio::test]
    async fn a_loopback_connection_is_refused_and_nothing_is_accepted() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
        listener.set_nonblocking(true).expect("nonblocking");
        let address = listener.local_addr().expect("address").to_string();
        let (_f, raw) = run_fixture("connect", &address, short()).await;
        let answer = marked(&raw).unwrap_or_default();
        assert!(
            answer == "ERR" || answer == "ERR-INIT",
            "the connection must not succeed: {raw:?}"
        );
        eprintln!("connect refused as {answer}");
        assert!(
            listener.accept().is_err(),
            "the listener must have accepted nothing"
        );
    }

    #[tokio::test]
    async fn no_child_process_can_be_started() {
        let (_f, raw) = run_fixture("spawn", "", short()).await;
        assert_eq!(marked(&raw).as_deref(), Some("ERR"), "{raw:?}");
        // The program's own executable is readable and executable for the
        // package, so only the one-process job limit can refuse this child.
        let (_f, raw) = run_fixture("spawn_self", "", short()).await;
        assert_eq!(marked(&raw).as_deref(), Some("ERR"), "{raw:?}");
    }

    #[tokio::test]
    async fn an_endless_loop_is_killed_at_the_wall_time() {
        let limits = Limits {
            wall: Duration::from_secs(2),
            ..Limits::default()
        };
        let started = Instant::now();
        let (f, raw) = run_fixture("spin", "", limits).await;
        assert!(raw.timed_out, "{raw:?}");
        assert_eq!(raw.exit_code, None);
        // The wall time plus one second, and a little room for the grants.
        assert!(
            started.elapsed() < Duration::from_millis(4500),
            "ended in {:?}",
            started.elapsed()
        );
        let pid: u32 = fs::read_to_string(f.work.join("pid.txt"))
            .expect("pid")
            .trim()
            .parse()
            .expect("pid number");
        assert!(process_is_gone(pid));
    }

    #[tokio::test]
    async fn memory_past_the_limit_kills_the_program() {
        let limits = Limits {
            memory_bytes: 64 * 1024 * 1024,
            ..short()
        };
        let (_f, raw) = run_fixture("alloc", "", limits).await;
        assert_eq!(marked(&raw), None, "{raw:?}");
        assert_ne!(raw.exit_code, Some(0), "{raw:?}");
    }

    #[tokio::test]
    async fn output_past_the_cap_is_cut_and_ends_the_run() {
        let (_f, raw) = run_fixture("flood", "", short()).await;
        assert!(raw.stdout_cut, "{raw:?}");
        assert!(raw.stdout.len() <= Limits::default().max_stdout);
        assert!(!raw.stdout.is_empty());
        assert!(!raw.timed_out);
    }

    #[tokio::test]
    async fn dropping_the_future_kills_the_process() {
        let _serial = SERIAL.lock().await;
        let f = Fixture::new("spin", "");
        let spec = f.spec(Limits {
            wall: Duration::from_secs(30),
            ..Limits::default()
        });
        let pid_file = f.work.join("pid.txt");
        let confiner = WindowsConfiner;
        {
            let run = confiner.run(spec);
            tokio::pin!(run);
            let wait_for_pid = async {
                for _ in 0..400 {
                    if fs::read_to_string(&pid_file).is_ok_and(|t| !t.trim().is_empty()) {
                        return true;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                false
            };
            tokio::select! {
                result = &mut run => panic!("the loop must still be running: {result:?}"),
                seen = wait_for_pid => assert!(seen, "the confined program never started"),
            }
            // `run` is dropped here, while the program is still spinning.
        }
        let pid: u32 = fs::read_to_string(&pid_file)
            .expect("pid")
            .trim()
            .parse()
            .expect("pid number");
        assert!(
            process_is_gone(pid),
            "the process must not outlive the future"
        );
    }

    #[tokio::test]
    async fn only_the_fixed_environment_reaches_the_program() {
        let (_f, raw) = run_fixture("env", "", short()).await;
        let names = marked(&raw).expect("env output");
        let names: Vec<&str> = names.split(',').collect();
        for secret in ["USERPROFILE", "APPDATA", "PATH", "USERNAME", "HOME"] {
            assert!(
                !names.iter().any(|n| n.eq_ignore_ascii_case(secret)),
                "{secret} must not be passed: {names:?}"
            );
        }
        let allowed = [
            "LOCALAPPDATA",
            "PYTHONDONTWRITEBYTECODE",
            "PYTHONIOENCODING",
            "SystemRoot",
            "TEMP",
            "TMP",
        ];
        let extra: Vec<&&str> = names
            .iter()
            .filter(|n| !allowed.iter().any(|a| a.eq_ignore_ascii_case(n)))
            .collect();
        assert!(extra.is_empty(), "unexpected environment names: {extra:?}");
    }

    #[tokio::test]
    async fn a_link_planted_in_work_is_removed_not_followed() {
        let (dir, file, secret) = canary_dir();
        let _serial = SERIAL.lock().await;
        let f = Fixture::new("hello", "");
        let link = f.work.join("escape");
        assert!(
            make_junction(&link, dir.path()),
            "the test needs a junction (mklink /J)"
        );
        let raw = WindowsConfiner.run(f.spec(short())).await.expect("run");
        assert_eq!(marked(&raw).as_deref(), Some("hello"), "{raw:?}");
        assert!(
            fs::symlink_metadata(&link).is_err(),
            "the junction is removed"
        );
        assert_eq!(fs::read_to_string(&file).expect("target untouched"), secret);
    }

    #[tokio::test]
    async fn a_link_in_the_runtime_fails_the_run_closed() {
        let (dir, _file, _secret) = canary_dir();
        let _serial = SERIAL.lock().await;
        let f = Fixture::new("hello", "");
        let link = f.runtime.join("escape");
        assert!(
            make_junction(&link, dir.path()),
            "the test needs a junction (mklink /J)"
        );
        let result = WindowsConfiner.run(f.spec(short())).await;
        assert_eq!(result.unwrap_err(), SandboxError::Io);
    }

    #[tokio::test]
    async fn a_relative_or_missing_program_is_refused_without_running() {
        let _serial = SERIAL.lock().await;
        let f = Fixture::new("hello", "");
        let mut spec = f.spec(short());
        spec.program = PathBuf::from("fixture.exe");
        assert_eq!(
            WindowsConfiner.run(spec).await.unwrap_err(),
            SandboxError::Launch
        );
        let mut spec = f.spec(short());
        spec.program = f.runtime.join("missing.exe");
        let before = USED_PROFILES.lock().expect("profiles").len();
        assert_eq!(
            WindowsConfiner.run(spec).await.unwrap_err(),
            SandboxError::Launch
        );
        assert_profiles_gone(before);
    }

    #[test]
    fn output_caps_cut_exactly_and_report_it() {
        let mut out = Vec::new();
        assert!(!append_capped(&mut out, b"abc", 5));
        assert!(append_capped(&mut out, b"defg", 5));
        assert_eq!(out, b"abcde");
        assert!(append_capped(&mut out, b"x", 5));
        assert_eq!(out, b"abcde");
    }

    #[test]
    fn command_line_quotes_like_the_windows_parser() {
        use ::windows::Win32::UI::Shell::CommandLineToArgvW;
        let program = OsStr::new(r"C:\Program Files\py\python.exe");
        let args: Vec<OsString> = ["-I", "main.py", "a b", r"ends\", "quote\"and\\"]
            .iter()
            .map(OsString::from)
            .collect();
        let line = command_line(program, &args).expect("line");
        let mut count = 0;
        // SAFETY: `line` is NUL-terminated; the result is freed below.
        let parsed = unsafe { CommandLineToArgvW(PCWSTR(line.as_ptr()), &mut count) };
        assert!(!parsed.is_null());
        // SAFETY: `count` entries were returned.
        let values: Vec<String> = unsafe { std::slice::from_raw_parts(parsed, count as usize) }
            .iter()
            // SAFETY: each entry is a NUL-terminated wide string.
            .map(|value| unsafe { value.to_string().expect("utf16") })
            .collect();
        // SAFETY: allocated by CommandLineToArgvW, freed once.
        unsafe { LocalFree(Some(HLOCAL(parsed.cast()))) };
        let mut expected = vec![program.to_string_lossy().into_owned()];
        expected.extend(args.iter().map(|a| a.to_string_lossy().into_owned()));
        assert_eq!(values, expected);
        assert_eq!(
            command_line(OsStr::new("a"), &[OsString::from("x\0y")]).unwrap_err(),
            SandboxError::Launch
        );
    }

    #[test]
    fn profile_names_are_unique_and_well_formed() {
        let a = random_hex();
        let b = random_hex();
        assert_eq!(a.len(), 16);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
