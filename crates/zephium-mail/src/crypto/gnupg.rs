//! [`Crypto`] over the GnuPG command-line tools: `gpg` (OpenPGP) and `gpgsm`
//! (S/MIME). Each call starts one child process with fixed arguments (only
//! checked fingerprints and the program's own options, never a name, an
//! address or message text), feeds it on stdin, reads stdout under a byte
//! bound and the machine status lines (`--status-fd 2`) from stderr, and
//! kills it at a deadline. Passphrases go through GnuPG's own agent and
//! pinentry; Zephium never sees one.
//!
//! The tools are looked up only in fixed install folders and the absolute
//! folders of `PATH`, never the working directory: Gpg4win first on
//! Windows, then `PATH`, then the copy that ships with Git for Windows;
//! GPG Suite, Homebrew and `/usr/local` on macOS.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{
    colons, status, Crypto, CryptoProblem, Decrypted, ImportSummary, Key, Protocol, Recipient,
    Signature, SignatureState, Signed, MAX_ENCRYPT_RECIPIENTS, MAX_IMPORT_BYTES,
};
use crate::limits::MAX_MESSAGE_BYTES;

/// How long a call that may wait on a passphrase prompt can take.
const PROMPT_DEADLINE: Duration = Duration::from_secs(180);
/// How long a call that never prompts can take.
const QUICK_DEADLINE: Duration = Duration::from_secs(30);
/// Most status and diagnostic bytes read.
const MAX_STDERR_BYTES: usize = 1024 * 1024;
/// Most bytes of a key listing.
const MAX_LISTING_BYTES: usize = 8 * 1024 * 1024;

/// One found program.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Tool {
    path: PathBuf,
    /// An MSYS2 build (the one in Git for Windows): it takes POSIX paths.
    msys: bool,
    /// `gpgsm` without a `dirmngr` beside it cannot check revocation.
    no_dirmngr: bool,
}

impl Tool {
    fn at(path: PathBuf) -> Self {
        let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let msys = folder.join("msys-2.0.dll").is_file();
        let dirmngr = ["dirmngr", "dirmngr.exe"]
            .iter()
            .any(|name| folder.join(name).is_file());
        Self {
            path,
            msys,
            no_dirmngr: !dirmngr,
        }
    }

    /// A path as this program reads it.
    fn path_arg(&self, path: &Path) -> OsString {
        if self.msys {
            posix_path(path).into()
        } else {
            path.as_os_str().to_owned()
        }
    }
}

/// The `PATH` for a child of `program`: the program's own folder first
/// (once), then `inherited`. `None` when the folder cannot be named.
fn child_path(program: &Path, inherited: Option<OsString>) -> Option<OsString> {
    let folder = program.parent().filter(|folder| folder.is_absolute())?;
    let mut folders = vec![folder.to_path_buf()];
    if let Some(inherited) = inherited {
        folders.extend(
            std::env::split_paths(&inherited)
                .filter(|other| !other.as_os_str().is_empty() && !same_folder(other, folder)),
        );
    }
    std::env::join_paths(folders).ok()
}

/// Two folder names that are the same folder, ignoring a trailing
/// separator and (on Windows) letter case.
fn same_folder(a: &Path, b: &Path) -> bool {
    let text = |path: &Path| {
        let text = path.to_string_lossy().replace('\\', "/");
        let text = text.trim_end_matches('/').to_owned();
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    text(a) == text(b)
}

/// `C:\Users\x` as MSYS2 spells it: `/c/Users/x`.
fn posix_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text).to_owned();
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        format!("/{}{}", (bytes[0] as char).to_ascii_lowercase(), &text[2..])
    } else {
        text
    }
}

/// The GnuPG on this computer.
#[derive(Clone, Debug, Default)]
pub struct GnuPg {
    gpg: Option<Tool>,
    gpgsm: Option<Tool>,
    home: Option<PathBuf>,
}

/// What one run gave.
struct Run {
    stdout: Vec<u8>,
    status: Vec<String>,
    success: bool,
}

impl GnuPg {
    /// Finds `gpg` and `gpgsm` in the usual places. Only checks that files
    /// exist; nothing is run.
    #[must_use]
    pub fn discover() -> Self {
        let gpg = find("gpg");
        // Prefer the `gpgsm` that sits beside the chosen `gpg`.
        let gpgsm = gpg
            .as_ref()
            .and_then(|tool| tool.path.parent())
            .map(|folder| folder.join(executable("gpgsm")))
            .filter(|path| path.is_file())
            .map(Tool::at)
            .or_else(|| find("gpgsm"));
        Self {
            gpg,
            gpgsm,
            home: None,
        }
    }

    /// These programs with their own keyring folder (tests).
    #[must_use]
    pub fn with_home(gpg: Option<PathBuf>, gpgsm: Option<PathBuf>, home: PathBuf) -> Self {
        Self {
            gpg: gpg.map(Tool::at),
            gpgsm: gpgsm.map(Tool::at),
            home: Some(home),
        }
    }

    /// Where the program for `protocol` is, if found.
    #[must_use]
    pub fn program(&self, protocol: Protocol) -> Option<&Path> {
        self.tool(protocol).map(|tool| tool.path.as_path())
    }

    fn tool(&self, protocol: Protocol) -> Option<&Tool> {
        match protocol {
            Protocol::OpenPgp => self.gpg.as_ref(),
            Protocol::Smime => self.gpgsm.as_ref(),
        }
    }

    fn run(
        &self,
        protocol: Protocol,
        args: &[OsString],
        input: &[u8],
        deadline: Duration,
        max_stdout: usize,
    ) -> Result<Run, CryptoProblem> {
        let tool = self.tool(protocol).ok_or(CryptoProblem::NoTool)?;
        let mut command = Command::new(&tool.path);
        command.args(["--batch", "--no-tty", "--status-fd", "2"]);
        if let Some(home) = &self.home {
            command.arg("--homedir").arg(tool.path_arg(home));
        }
        match protocol {
            // Verifying never fetches the signer's key from the network.
            Protocol::OpenPgp => {
                command.arg("--no-auto-key-retrieve");
            }
            // Without dirmngr, revocation cannot be checked at all; gpgsm
            // would then fail every check. The signature is still checked,
            // but never reported as trusted (see `untrusted_without_dirmngr`).
            Protocol::Smime if tool.no_dirmngr => {
                command.args(["--disable-crl-checks", "--disable-dirmngr"]);
            }
            Protocol::Smime => {}
        }
        // An MSYS2 build starts its key database daemon (`keyboxd`, in
        // `usr/lib/gnupg`) by path; that program loads the MSYS2 runtime
        // from the tool's own folder only when that folder is on `PATH`.
        // Zephium's `PATH` does not name Git's `usr/bin`, so without this
        // every listing failed whenever no `keyboxd` was already running
        // (T-764).
        if tool.msys {
            if let Some(path) = child_path(&tool.path, std::env::var_os("PATH")) {
                command.env("PATH", path);
            }
        }
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|_| CryptoProblem::NoTool)?;
        let mut stdin = child.stdin.take().ok_or(CryptoProblem::Refused)?;
        let mut stdout = child.stdout.take().ok_or(CryptoProblem::Refused)?;
        let mut stderr = child.stderr.take().ok_or(CryptoProblem::Refused)?;
        let input = input.to_vec();
        let writer = std::thread::spawn(move || {
            // A program that stops reading early (a refusal) closes the pipe.
            let _ = stdin.write_all(&input);
        });
        let out = std::thread::spawn(move || read_bounded(&mut stdout, max_stdout));
        let err = std::thread::spawn(move || read_bounded(&mut stderr, MAX_STDERR_BYTES));
        let started = Instant::now();
        let exit = loop {
            match child.try_wait() {
                Ok(Some(exit)) => break Some(exit),
                Ok(None) if started.elapsed() < deadline => {
                    std::thread::sleep(Duration::from_millis(15));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        let _ = writer.join();
        let (stdout, stdout_over) = out.join().unwrap_or_default();
        let (stderr, _) = err.join().unwrap_or_default();
        let exit = exit.ok_or(CryptoProblem::Timeout)?;
        if stdout_over {
            return Err(CryptoProblem::TooLarge);
        }
        Ok(Run {
            stdout,
            status: status::lines(&stderr),
            success: exit.success(),
        })
    }

    /// Fills in who signed, from the keyring, and marks a signature that
    /// could not be fully checked as untrusted.
    fn finish_signature(&self, protocol: Protocol, mut signature: Signature) -> Signature {
        if let Some(fingerprint) = &signature.fingerprint {
            if let Ok(keys) = self.keys(protocol, false) {
                if let Some(key) = keys.iter().find(|key| &key.fingerprint == fingerprint) {
                    signature.signer_emails.clone_from(&key.emails);
                    if signature.signer.is_none() || protocol == Protocol::Smime {
                        signature.signer = key
                            .user_ids
                            .iter()
                            .find(|id| !id.starts_with('/') && !id.starts_with("CN="))
                            .or_else(|| key.user_ids.first())
                            .cloned();
                    }
                }
            }
        }
        if protocol == Protocol::Smime && self.untrusted_without_dirmngr() {
            signature.trusted = false;
        }
        signature
    }

    fn untrusted_without_dirmngr(&self) -> bool {
        self.gpgsm.as_ref().is_some_and(|tool| tool.no_dirmngr)
    }
}

/// Reads at most `max` bytes, then drains the rest so the child never
/// blocks on a full pipe. The flag says whether more came.
fn read_bounded(reader: &mut impl Read, max: usize) -> (Vec<u8>, bool) {
    let mut kept = Vec::new();
    let mut over = false;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                if kept.len() + read > max {
                    over = true;
                } else if !over {
                    kept.extend_from_slice(&buffer[..read]);
                }
            }
        }
    }
    (kept, over)
}

fn executable(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

fn find(name: &str) -> Option<Tool> {
    let file = executable(name);
    let mut folders: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(root) = std::env::var_os(variable) {
                folders.push(PathBuf::from(root).join("GnuPG").join("bin"));
            }
        }
    } else {
        folders.extend(
            [
                "/usr/local/MacGPG2/bin",
                "/opt/homebrew/bin",
                "/usr/local/bin",
            ]
            .iter()
            .map(PathBuf::from),
        );
    }
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path).filter(|folder| folder.is_absolute()));
    }
    if cfg!(windows) {
        for variable in ["ProgramFiles", "LOCALAPPDATA"] {
            if let Some(root) = std::env::var_os(variable) {
                let root = PathBuf::from(root);
                folders.push(root.join("Git").join("usr").join("bin"));
                folders.push(root.join("Programs").join("Git").join("usr").join("bin"));
            }
        }
    }
    folders
        .into_iter()
        .map(|folder| folder.join(&file))
        .find(|path| path.is_file())
        .map(Tool::at)
}

/// A file that holds a detached signature while it is checked, removed when
/// dropped. Only signatures go to disk: they are not secret.
struct SignatureFile(PathBuf);

impl SignatureFile {
    fn write(bytes: &[u8]) -> Result<Self, CryptoProblem> {
        let path = std::env::temp_dir().join(format!(
            "zephium-sig-{}.bin",
            ulid::Ulid::new().to_string().to_ascii_lowercase()
        ));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|_| CryptoProblem::Refused)?;
        let file_guard = Self(path);
        file.write_all(bytes).map_err(|_| CryptoProblem::Refused)?;
        Ok(file_guard)
    }
}

impl Drop for SignatureFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The keys a listing run gave. A run that failed and listed nothing is
/// an error, not an empty keyring: GnuPG could not read its key database
/// (T-764), and reporting that as "a key is missing" sent the person to
/// look for a key that was there all along.
fn listed(protocol: Protocol, run: &Run, secret: bool) -> Result<Vec<Key>, CryptoProblem> {
    let keys = colons::parse_keys(protocol, &String::from_utf8_lossy(&run.stdout), secret);
    if keys.is_empty() && !run.success {
        return Err(status::failure(&run.status)
            .filter(|problem| *problem == CryptoProblem::Timeout)
            .unwrap_or(CryptoProblem::Refused));
    }
    Ok(keys)
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

fn checked(fingerprint: &str) -> Result<String, CryptoProblem> {
    if super::fingerprint_ok(fingerprint) {
        Ok(fingerprint.to_ascii_uppercase())
    } else {
        Err(CryptoProblem::NotFound)
    }
}

impl Crypto for GnuPg {
    fn available(&self, protocol: Protocol) -> bool {
        self.tool(protocol).is_some()
    }

    fn decrypt(&self, protocol: Protocol, input: &[u8]) -> Result<Decrypted, CryptoProblem> {
        if input.len() > MAX_MESSAGE_BYTES {
            return Err(CryptoProblem::TooLarge);
        }
        let run = self.run(
            protocol,
            &os(&["--decrypt"]),
            input,
            PROMPT_DEADLINE,
            MAX_MESSAGE_BYTES,
        )?;
        status::decrypted(&run.status)?;
        let signature = status::signature(&run.status)
            .map(|signature| self.finish_signature(protocol, signature));
        Ok(Decrypted {
            plain: run.stdout,
            signature,
        })
    }

    fn verify_detached(
        &self,
        protocol: Protocol,
        data: &[u8],
        signature: &[u8],
    ) -> Result<Signature, CryptoProblem> {
        if data.len() > MAX_MESSAGE_BYTES || signature.len() > MAX_IMPORT_BYTES {
            return Err(CryptoProblem::TooLarge);
        }
        let tool = self.tool(protocol).ok_or(CryptoProblem::NoTool)?;
        let file = SignatureFile::write(signature)?;
        let args = vec![
            OsString::from("--verify"),
            tool.path_arg(&file.0),
            OsString::from("-"),
        ];
        let run = self.run(protocol, &args, data, QUICK_DEADLINE, 64 * 1024)?;
        let found = status::signature(&run.status).ok_or(CryptoProblem::Malformed)?;
        Ok(self.finish_signature(protocol, found))
    }

    fn verify_opaque(
        &self,
        protocol: Protocol,
        input: &[u8],
    ) -> Result<(Vec<u8>, Signature), CryptoProblem> {
        if input.len() > MAX_MESSAGE_BYTES {
            return Err(CryptoProblem::TooLarge);
        }
        let args = match protocol {
            // `--decrypt` on a signed (not encrypted) message prints its
            // content and checks the signature.
            Protocol::OpenPgp => os(&["--decrypt"]),
            Protocol::Smime => os(&["--output", "-", "--verify", "-"]),
        };
        let run = self.run(protocol, &args, input, QUICK_DEADLINE, MAX_MESSAGE_BYTES)?;
        let found = status::signature(&run.status).ok_or(CryptoProblem::Malformed)?;
        if found.state == SignatureState::Error && run.stdout.is_empty() {
            return Err(CryptoProblem::Malformed);
        }
        Ok((run.stdout, self.finish_signature(protocol, found)))
    }

    fn sign_detached(
        &self,
        protocol: Protocol,
        signer: &str,
        data: &[u8],
    ) -> Result<Signed, CryptoProblem> {
        if data.len() > MAX_MESSAGE_BYTES {
            return Err(CryptoProblem::TooLarge);
        }
        let signer = checked(signer)?;
        let args = match protocol {
            // The key is named by its primary fingerprint (no `!`), so
            // GnuPG picks its signing subkey when the primary cannot sign.
            Protocol::OpenPgp => vec![
                "--armor".into(),
                "--local-user".into(),
                signer,
                "--detach-sign".into(),
            ],
            Protocol::Smime => vec!["--local-user".into(), signer, "--detach-sign".into()],
        };
        let args: Vec<OsString> = args.into_iter().map(OsString::from).collect();
        let run = self.run(protocol, &args, data, PROMPT_DEADLINE, MAX_IMPORT_BYTES)?;
        let micalg = status::micalg(&run.status, protocol);
        match (run.success, micalg) {
            (true, Some(micalg)) if !run.stdout.is_empty() => Ok(Signed {
                signature: run.stdout,
                micalg,
            }),
            _ => Err(status::failure(&run.status).unwrap_or(CryptoProblem::Refused)),
        }
    }

    fn encrypt(
        &self,
        protocol: Protocol,
        recipients: &[Recipient],
        signer: Option<&str>,
        data: &[u8],
    ) -> Result<Vec<u8>, CryptoProblem> {
        if data.len() > MAX_MESSAGE_BYTES {
            return Err(CryptoProblem::TooLarge);
        }
        if recipients.is_empty() || recipients.len() > MAX_ENCRYPT_RECIPIENTS {
            return Err(CryptoProblem::Refused);
        }
        let mut args: Vec<String> = Vec::new();
        match protocol {
            Protocol::OpenPgp => {
                // Zephium already decided these keys may be used (see
                // `keys::can_encrypt_to`), so GnuPG's own trust prompt is off.
                args.extend(["--armor".into(), "--trust-model".into(), "always".into()]);
                for recipient in recipients {
                    let flag = if recipient.hidden { "-R" } else { "-r" };
                    args.push(flag.into());
                    // No `!`: GnuPG takes the key's encryption subkey.
                    args.push(checked(&recipient.fingerprint)?);
                }
                if let Some(signer) = signer {
                    args.extend(["--local-user".into(), checked(signer)?, "--sign".into()]);
                }
                args.push("--encrypt".into());
            }
            Protocol::Smime => {
                if signer.is_some() {
                    return Err(CryptoProblem::Refused);
                }
                for recipient in recipients {
                    args.push("-r".into());
                    args.push(checked(&recipient.fingerprint)?);
                }
                args.push("--encrypt".into());
            }
        }
        let args: Vec<OsString> = args.into_iter().map(OsString::from).collect();
        let run = self.run(
            protocol,
            &args,
            data,
            PROMPT_DEADLINE,
            MAX_MESSAGE_BYTES * 2,
        )?;
        if run.success && !run.stdout.is_empty() {
            Ok(run.stdout)
        } else {
            Err(status::failure(&run.status).unwrap_or(CryptoProblem::Refused))
        }
    }

    fn keys(&self, protocol: Protocol, secret: bool) -> Result<Vec<Key>, CryptoProblem> {
        let listing = |secret: bool| -> Result<Vec<Key>, CryptoProblem> {
            let mut args = vec!["--with-colons"];
            if protocol == Protocol::OpenPgp {
                args.push("--fixed-list-mode");
            }
            args.push(if secret {
                "--list-secret-keys"
            } else {
                "--list-keys"
            });
            let run = self.run(protocol, &os(&args), &[], QUICK_DEADLINE, MAX_LISTING_BYTES)?;
            listed(protocol, &run, secret)
        };
        let own = listing(true)?;
        if secret {
            return Ok(own);
        }
        let mut keys = listing(false)?;
        for key in &mut keys {
            key.secret = own.iter().any(|mine| mine.fingerprint == key.fingerprint);
        }
        Ok(keys)
    }

    fn import(&self, protocol: Protocol, data: &[u8]) -> Result<ImportSummary, CryptoProblem> {
        if data.is_empty() {
            return Err(CryptoProblem::Malformed);
        }
        if data.len() > MAX_IMPORT_BYTES {
            return Err(CryptoProblem::TooLarge);
        }
        // A secret key or a PKCS #12 file asks for its passphrase.
        let run = self.run(
            protocol,
            &os(&["--import"]),
            data,
            PROMPT_DEADLINE,
            64 * 1024,
        )?;
        match status::import_summary(&run.status) {
            Some(summary) if summary.considered > 0 => Ok(summary),
            _ => Err(status::failure(&run.status)
                .filter(|problem| *problem == CryptoProblem::Cancelled)
                .unwrap_or(CryptoProblem::Malformed)),
        }
    }

    fn export(&self, protocol: Protocol, fingerprint: &str) -> Result<Vec<u8>, CryptoProblem> {
        let fingerprint = checked(fingerprint)?;
        let args = vec![
            OsString::from("--armor"),
            OsString::from("--export"),
            OsString::from(fingerprint),
        ];
        let run = self.run(protocol, &args, &[], QUICK_DEADLINE, MAX_IMPORT_BYTES)?;
        if run.stdout.is_empty() {
            Err(CryptoProblem::NotFound)
        } else {
            Ok(run.stdout)
        }
    }

    fn delete(&self, protocol: Protocol, fingerprint: &str) -> Result<(), CryptoProblem> {
        let fingerprint = checked(fingerprint)?;
        let keys = self.keys(protocol, false)?;
        let key = keys
            .iter()
            .find(|key| key.fingerprint == fingerprint)
            .ok_or(CryptoProblem::NotFound)?;
        if key.secret {
            return Err(CryptoProblem::Refused);
        }
        let mut args = Vec::new();
        if protocol == Protocol::OpenPgp {
            args.push(OsString::from("--yes"));
        }
        args.push(OsString::from("--delete-keys"));
        args.push(OsString::from(fingerprint));
        let run = self.run(protocol, &args, &[], QUICK_DEADLINE, 64 * 1024)?;
        if run.success {
            Ok(())
        } else {
            Err(status::failure(&run.status).unwrap_or(CryptoProblem::Refused))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paths_become_msys_paths() {
        assert_eq!(
            posix_path(Path::new(r"C:\Users\x\AppData\Local\Temp\k")),
            "/c/Users/x/AppData/Local/Temp/k"
        );
        assert_eq!(posix_path(Path::new(r"\\?\D:\a")), "/d/a");
        assert_eq!(posix_path(Path::new("/tmp/k")), "/tmp/k");
    }

    #[test]
    fn the_tools_folder_leads_the_child_path_once() {
        let (program, other) = if cfg!(windows) {
            (
                Path::new(r"C:\Program Files\Git\usr\bin\gpg.exe"),
                r"C:\Windows\system32",
            )
        } else {
            (Path::new("/opt/git/usr/bin/gpg"), "/usr/bin")
        };
        let folder = program.parent().unwrap().to_path_buf();
        let inherited = std::env::join_paths([
            PathBuf::from(other),
            folder.clone(),
            PathBuf::from(format!("{}/", folder.display())),
        ])
        .unwrap();
        let path = child_path(program, Some(inherited)).unwrap();
        let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(folders, vec![folder.clone(), PathBuf::from(other)]);
        // Nothing inherited: the folder alone.
        let alone: Vec<PathBuf> =
            std::env::split_paths(&child_path(program, None).unwrap()).collect();
        assert_eq!(alone, vec![folder]);
        // A bare name has no folder to add.
        assert_eq!(child_path(Path::new("gpg"), None), None);
    }

    /// What Git's `gpg` printed, started without its folder on `PATH` and no
    /// `keyboxd` running (T-764): nothing on stdout, exit 2.
    #[test]
    fn a_listing_that_failed_is_an_error_not_an_empty_keyring() {
        let failed = Run {
            stdout: Vec::new(),
            status: status::lines(b"gpg: can't connect to the keyboxd: Configuration error\n[GNUPG:] FAILURE gpg-exit 33554433\n"),
            success: false,
        };
        assert_eq!(
            listed(Protocol::OpenPgp, &failed, true).unwrap_err(),
            CryptoProblem::Refused
        );
        // An empty keyring that listed fine is just empty.
        let empty = Run {
            stdout: b"tru::1:1796988271:0:3:1:5\n".to_vec(),
            status: Vec::new(),
            success: true,
        };
        assert!(listed(Protocol::OpenPgp, &empty, true).unwrap().is_empty());
        // Keys listed by a run that also complained are kept.
        let partial = Run {
            stdout: b"sec:u:255:22:0E01DB0EEC3A2787:1797026254:1797112654::u:::scESC:::+::ed25519:::0:\nfpr:::::::::E2F0630FAA2A2A7F715D3C7D0E01DB0EEC3A2787:\nuid:u::::1797026254::CF::QA <qa@example.org>::::::::::0:\n".to_vec(),
            status: Vec::new(),
            success: false,
        };
        assert_eq!(listed(Protocol::OpenPgp, &partial, true).unwrap().len(), 1);
    }

    #[test]
    fn a_missing_tool_is_no_tool() {
        let none = GnuPg::default();
        assert!(!none.available(Protocol::OpenPgp));
        assert_eq!(
            none.decrypt(Protocol::OpenPgp, b"x").unwrap_err(),
            CryptoProblem::NoTool
        );
        assert_eq!(
            none.sign_detached(Protocol::Smime, "nothex", b"x")
                .unwrap_err(),
            CryptoProblem::NotFound
        );
    }

    #[test]
    fn reading_is_bounded_and_drains() {
        let data = vec![7u8; 200_000];
        let (kept, over) = read_bounded(&mut data.as_slice(), 100_000);
        assert!(over);
        assert!(kept.len() <= 100_000);
        let (kept, over) = read_bounded(&mut &b"abc"[..], 10);
        assert_eq!((kept.as_slice(), over), (&b"abc"[..], false));
    }
}
