//! Finding a Python without running it, and a private runtime copy (T-589).
//!
//! Python is never assumed, never downloaded, never installed and never
//! executed here. An install is found by reading records only (the PEP 514
//! registry entries, the usual install folders, the folders on `PATH`) and is
//! accepted only when its files look right: a real `python.exe` (not the
//! Microsoft Store alias, not a virtual environment, not an empty file), a
//! `python3NN.dll` that names the version, and `Lib\os.py`. The version
//! comes from the DLL's file name.
//!
//! Only a bounded copy of the standard library and the DLLs goes into a
//! folder Zephium owns, so the sandbox's grants touch that copy and never the
//! person's own install.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::SandboxError;

/// The oldest Python the sandbox accepts: 3.10.
const MIN_MINOR: u8 = 10;
/// The newest DLL name looked for: `python320.dll`.
const MAX_MINOR: u8 = 20;
/// A real `python.exe` is larger than this; the Store alias and stubs are not.
const MIN_EXE_BYTES: u64 = 10 * 1024;
/// Registry sub-keys and folder entries read from one source.
const MAX_LISTED: usize = 32;
/// Longest registry string accepted, in characters.
const MAX_REGISTRY_CHARS: usize = 520;
/// Bounds of the runtime copy.
const MAX_COPY_FILES: usize = 20_000;
const MAX_COPY_BYTES: u64 = 150 * 1024 * 1024;
const READY: &str = ".ready";

/// Folder names that are never copied, at any depth.
const SKIPPED_FOLDERS: &[&str] = &[
    "site-packages",
    "test",
    "tests",
    "idlelib",
    "tkinter",
    "turtledemo",
    "ensurepip",
    "venv",
    "lib2to3",
    "__pycache__",
];

/// A Python installation that passed [`valid_install`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Install {
    /// Its `python.exe`.
    pub exe: PathBuf,
    /// Its folder.
    pub root: PathBuf,
    /// Major and minor version, from the DLL's file name.
    pub version: (u8, u8),
}

/// Where installs may be looked for. The real [`SystemEnv`] reads the
/// registry, the environment and the disk; tests give their own folders.
pub(crate) trait Env {
    /// Install folders recorded in the registry (PEP 514), per-user first.
    fn registry_roots(&self) -> Vec<PathBuf>;
    /// The usual install folders.
    fn known_folders(&self) -> Vec<PathBuf>;
    /// Every `PATH` entry.
    fn path_entries(&self) -> Vec<PathBuf>;
}

/// The real system.
pub(crate) struct SystemEnv;

impl Env for SystemEnv {
    fn registry_roots(&self) -> Vec<PathBuf> {
        #[cfg(windows)]
        {
            registry::roots()
        }
        #[cfg(not(windows))]
        {
            Vec::new()
        }
    }

    fn known_folders(&self) -> Vec<PathBuf> {
        let mut folders = Vec::new();
        let bases = [
            std::env::var_os("LOCALAPPDATA")
                .map(|base| PathBuf::from(base).join("Programs").join("Python")),
            std::env::var_os("ProgramFiles").map(PathBuf::from),
        ];
        for base in bases.into_iter().flatten() {
            let Ok(entries) = fs::read_dir(&base) else {
                continue;
            };
            let mut found: Vec<(u32, PathBuf)> = entries
                .take(MAX_LISTED)
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_str()?.to_owned();
                    let digits = name.strip_prefix("Python3")?;
                    // `Python313`, `Python313-32`: the minor version leads.
                    let minor: String = digits.chars().take_while(char::is_ascii_digit).collect();
                    let is_dir = entry.file_type().ok()?.is_dir();
                    (is_dir && !minor.is_empty())
                        .then(|| (minor.parse().unwrap_or(0), entry.path()))
                })
                .collect();
            found.sort_by_key(|f| std::cmp::Reverse(f.0));
            folders.extend(found.into_iter().map(|(_, path)| path));
        }
        folders
    }

    fn path_entries(&self) -> Vec<PathBuf> {
        std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).collect())
            .unwrap_or_default()
    }
}

/// Finds a usable Python on this computer, or `None`. Nothing is executed.
pub(crate) fn find() -> Option<Install> {
    find_with(&SystemEnv)
}

/// [`find`] against a given [`Env`].
pub(crate) fn find_with(env: &dyn Env) -> Option<Install> {
    let sources: [Vec<PathBuf>; 3] = [
        env.registry_roots(),
        env.known_folders(),
        env.path_entries(),
    ];
    for (index, source) in sources.iter().enumerate() {
        let mut best: Option<Install> = None;
        for folder in source.iter().take(MAX_LISTED * 4) {
            let Some(install) = valid_install(folder) else {
                continue;
            };
            if index == 2 {
                // PATH: the first valid entry wins, as the system would.
                return Some(install);
            }
            // Registry and known folders: the highest version, earlier wins ties.
            if best.as_ref().is_none_or(|b| install.version > b.version) {
                best = Some(install);
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

fn is_reparse_point(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn is_real_file(path: &Path, min_bytes: u64) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| {
        meta.file_type().is_file() && !is_reparse_point(&meta) && meta.len() >= min_bytes
    })
}

/// The version named by the highest `python3NN.dll` in `folder`.
fn dll_version(folder: &Path) -> Option<u8> {
    (MIN_MINOR..=MAX_MINOR)
        .rev()
        .find(|minor| is_real_file(&folder.join(format!("python3{minor}.dll")), 1))
}

/// Whether `folder` is an install the sandbox may copy from: nothing is run,
/// only file names, sizes and kinds are looked at.
pub(crate) fn valid_install(folder: &Path) -> Option<Install> {
    if !folder.is_absolute() {
        return None;
    }
    // The Microsoft Store alias lives under WindowsApps.
    if folder.components().any(|part| {
        matches!(part, Component::Normal(name) if name.to_string_lossy().eq_ignore_ascii_case("WindowsApps"))
    }) {
        return None;
    }
    let exe = folder.join("python.exe");
    if !is_real_file(&exe, MIN_EXE_BYTES) {
        return None;
    }
    let minor = dll_version(folder)?;
    if !is_real_file(&folder.join("Lib").join("os.py"), 1) {
        return None;
    }
    // A virtual environment is not an install.
    if folder.join("pyvenv.cfg").exists()
        || folder
            .parent()
            .is_some_and(|parent| parent.join("pyvenv.cfg").exists())
    {
        return None;
    }
    Some(Install {
        exe,
        root: folder.to_path_buf(),
        version: (3, minor),
    })
}

/// A private, ready-to-use copy of a Python's runtime.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Runtime {
    /// The copy's folder.
    pub dir: PathBuf,
    /// Its `python.exe`: the only program the sandbox ever starts.
    pub exe: PathBuf,
    /// For example `3.13`.
    pub version: String,
}

/// Bounds of one copy; tests lower them.
#[derive(Clone, Copy)]
struct Bounds {
    files: usize,
    bytes: u64,
}

/// Copies the runtime of `install` into `<dest_root>/python-3.NN` once.
pub(crate) fn prepare_runtime(
    install: &Install,
    dest_root: &Path,
) -> Result<Runtime, SandboxError> {
    prepare_with(
        install,
        dest_root,
        Bounds {
            files: MAX_COPY_FILES,
            bytes: MAX_COPY_BYTES,
        },
    )
    .map(|(runtime, _)| runtime)
}

/// The marker content that says the copy matches the source DLL.
fn marker_for(dll: &Path) -> Option<String> {
    let meta = fs::metadata(dll).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(format!("{}:{modified}", meta.len()))
}

/// Returns the runtime and whether files were copied in this call.
fn prepare_with(
    install: &Install,
    dest_root: &Path,
    bounds: Bounds,
) -> Result<(Runtime, bool), SandboxError> {
    let minor = install.version.1;
    if install.version.0 != 3 || !(MIN_MINOR..=MAX_MINOR).contains(&minor) {
        return Err(SandboxError::Io);
    }
    let version = format!("3.{minor}");
    let dll_name = format!("python3{minor}.dll");
    let dll = install.root.join(&dll_name);
    let marker = marker_for(&dll).ok_or(SandboxError::Io)?;
    let dir = dest_root.join(format!("python-{version}"));
    let runtime = Runtime {
        exe: dir.join("python.exe"),
        dir: dir.clone(),
        version,
    };
    if fs::read_to_string(dir.join(READY)).is_ok_and(|text| text == marker)
        && is_real_file(&runtime.exe, 1)
    {
        return Ok((runtime, false));
    }
    fs::create_dir_all(dest_root).map_err(|_| SandboxError::Io)?;
    let temp = dest_root.join(format!(".python-3.{minor}.tmp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    let copied = copy_runtime(install, &temp, &dll_name, bounds).and_then(|()| {
        // The marker goes last: a half copy never has one.
        fs::write(temp.join(READY), &marker).map_err(|_| SandboxError::Io)?;
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|_| SandboxError::Io)?;
        }
        fs::rename(&temp, &dir).map_err(|_| SandboxError::Io)
    });
    if let Err(error) = copied {
        let _ = fs::remove_dir_all(&temp);
        return Err(error);
    }
    Ok((runtime, true))
}

struct Budget {
    files: usize,
    bytes: u64,
    bounds: Bounds,
}

impl Budget {
    fn take(&mut self, len: u64) -> Result<(), SandboxError> {
        self.files += 1;
        self.bytes = self.bytes.saturating_add(len);
        if self.files > self.bounds.files || self.bytes > self.bounds.bytes {
            return Err(SandboxError::Io);
        }
        Ok(())
    }
}

fn copy_runtime(
    install: &Install,
    temp: &Path,
    dll_name: &str,
    bounds: Bounds,
) -> Result<(), SandboxError> {
    fs::create_dir_all(temp).map_err(|_| SandboxError::Io)?;
    let mut budget = Budget {
        files: 0,
        bytes: 0,
        bounds,
    };
    let top_files = [
        "python.exe",
        "python3.dll",
        dll_name,
        "vcruntime140.dll",
        "vcruntime140_1.dll",
        "LICENSE.txt",
    ];
    for name in top_files {
        let from = install.root.join(name);
        if is_real_file(&from, 0) {
            copy_file(&from, &temp.join(name), &mut budget)?;
        } else if name == "python.exe" || name == dll_name {
            return Err(SandboxError::Io);
        }
    }
    for folder in ["DLLs", "Lib"] {
        let from = install.root.join(folder);
        if fs::symlink_metadata(&from)
            .is_ok_and(|m| m.file_type().is_dir() && !is_reparse_point(&m))
        {
            copy_tree(&from, &temp.join(folder), folder == "DLLs", &mut budget)?;
        } else if folder == "Lib" {
            return Err(SandboxError::Io);
        }
    }
    Ok(())
}

fn copy_file(from: &Path, to: &Path, budget: &mut Budget) -> Result<(), SandboxError> {
    let meta = fs::symlink_metadata(from).map_err(|_| SandboxError::Io)?;
    if !meta.file_type().is_file() || is_reparse_point(&meta) {
        return Ok(());
    }
    budget.take(meta.len())?;
    // The copy reads at most the size that was counted.
    let mut source = fs::File::open(from)
        .map_err(|_| SandboxError::Io)?
        .take(meta.len() + 1);
    let mut target = fs::File::create(to).map_err(|_| SandboxError::Io)?;
    let written = std::io::copy(&mut source, &mut target).map_err(|_| SandboxError::Io)?;
    if written > meta.len() {
        return Err(SandboxError::Io);
    }
    Ok(())
}

/// A name that is safe to use as one path component of the copy.
fn safe_name(name: &std::ffi::OsStr) -> bool {
    let path = Path::new(name);
    let mut parts = path.components();
    matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none()
}

fn tk_related(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("tcl") || lower.starts_with("tk") || lower.starts_with("_tkinter")
}

fn copy_tree(from: &Path, to: &Path, dlls: bool, budget: &mut Budget) -> Result<(), SandboxError> {
    let mut pending = vec![(from.to_path_buf(), to.to_path_buf())];
    while let Some((source, target)) = pending.pop() {
        fs::create_dir_all(&target).map_err(|_| SandboxError::Io)?;
        for entry in fs::read_dir(&source).map_err(|_| SandboxError::Io)? {
            let entry = entry.map_err(|_| SandboxError::Io)?;
            let name = entry.file_name();
            if !safe_name(&name) {
                return Err(SandboxError::Io);
            }
            let text = name.to_string_lossy();
            let meta = fs::symlink_metadata(entry.path()).map_err(|_| SandboxError::Io)?;
            // A link is never followed.
            if is_reparse_point(&meta) {
                continue;
            }
            if meta.file_type().is_dir() {
                if SKIPPED_FOLDERS
                    .iter()
                    .any(|skip| text.eq_ignore_ascii_case(skip))
                {
                    continue;
                }
                pending.push((entry.path(), target.join(&name)));
            } else if meta.file_type().is_file() {
                if dlls && tk_related(&text) {
                    continue;
                }
                copy_file(&entry.path(), &target.join(&name), budget)?;
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
mod registry {
    //! PEP 514: `Software\Python\PythonCore\<tag>\InstallPath`, read with
    //! fixed buffers and bounded counts. Nothing found is run.

    use std::path::PathBuf;

    use ::windows::core::{PCWSTR, PWSTR};
    use ::windows::Win32::Foundation::ERROR_SUCCESS;
    use ::windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
        HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ,
    };

    use super::{MAX_LISTED, MAX_REGISTRY_CHARS};

    const CORE: &str = r"Software\Python\PythonCore";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// A tag such as `3.13` or `3.13-64` and its minor version.
    fn tag_minor(tag: &str) -> Option<u32> {
        let rest = tag.strip_prefix("3.")?;
        let (minor, suffix) = rest.split_at(
            rest.find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len()),
        );
        if minor.is_empty() || !(suffix.is_empty() || suffix == "-64") {
            return None;
        }
        minor.parse().ok()
    }

    fn sub_keys(root: HKEY) -> Vec<String> {
        let path = wide(CORE);
        let mut key = HKEY::default();
        // SAFETY: `path` is NUL-terminated; `key` is a valid out pointer.
        let opened =
            unsafe { RegOpenKeyExW(root, PCWSTR(path.as_ptr()), None, KEY_READ, &mut key) };
        if opened != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut names = Vec::new();
        for index in 0..MAX_LISTED as u32 {
            let mut buffer = [0u16; 128];
            let mut length = buffer.len() as u32;
            // SAFETY: the buffer and its length describe the same allocation.
            let status = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    Some(PWSTR(buffer.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            if let Ok(name) = String::from_utf16(&buffer[..length as usize]) {
                names.push(name);
            }
        }
        // SAFETY: `key` was opened above and is closed once.
        unsafe {
            let _ = RegCloseKey(key);
        }
        names
    }

    /// A string value (the default one when `value` is `None`), or `None`.
    fn read_string(root: HKEY, subkey: &str, value: Option<&str>) -> Option<String> {
        let subkey = wide(subkey);
        let value = value.map(wide);
        let mut buffer = [0u16; MAX_REGISTRY_CHARS + 1];
        let mut bytes = (buffer.len() * 2) as u32;
        // SAFETY: every pointer refers to a live buffer of the stated size.
        let status = unsafe {
            RegGetValueW(
                root,
                PCWSTR(subkey.as_ptr()),
                value
                    .as_ref()
                    .map_or(PCWSTR::null(), |value| PCWSTR(value.as_ptr())),
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let units = (bytes as usize / 2).min(buffer.len());
        let end = buffer[..units]
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(units);
        if end == 0 || end > MAX_REGISTRY_CHARS {
            return None;
        }
        String::from_utf16(&buffer[..end]).ok()
    }

    /// Install folders of both hives, per-user first, highest version first.
    pub(super) fn roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let mut tags: Vec<(u32, String)> = sub_keys(hive)
                .into_iter()
                .filter_map(|tag| Some((tag_minor(&tag)?, tag)))
                .collect();
            tags.sort_by_key(|t| std::cmp::Reverse(t.0));
            for (_, tag) in tags {
                let key = format!(r"{CORE}\{tag}\InstallPath");
                if let Some(path) = read_string(hive, &key, None) {
                    roots.push(PathBuf::from(path));
                }
                if let Some(exe) = read_string(hive, &key, Some("ExecutablePath")) {
                    if let Some(parent) = PathBuf::from(exe).parent() {
                        roots.push(parent.to_path_buf());
                    }
                }
            }
        }
        roots
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn tags_name_a_64_bit_python_3_minor() {
            assert_eq!(tag_minor("3.13"), Some(13));
            assert_eq!(tag_minor("3.12-64"), Some(12));
            assert_eq!(tag_minor("3.13-32"), None);
            assert_eq!(tag_minor("3.13-arm64"), None);
            assert_eq!(tag_minor("2.7"), None);
            assert_eq!(tag_minor("3."), None);
            assert_eq!(tag_minor("3.x"), None);
            assert_eq!(tag_minor(""), None);
        }

        #[test]
        fn the_real_registry_can_be_read_without_running_anything() {
            // Whatever is installed here, reading must not panic or hang and
            // every answer is a plain path.
            for root in roots() {
                assert!(!root.as_os_str().is_empty());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct FakeEnv {
        registry: Vec<PathBuf>,
        known: Vec<PathBuf>,
        path: Vec<PathBuf>,
    }

    impl Env for FakeEnv {
        fn registry_roots(&self) -> Vec<PathBuf> {
            self.registry.clone()
        }
        fn known_folders(&self) -> Vec<PathBuf> {
            self.known.clone()
        }
        fn path_entries(&self) -> Vec<PathBuf> {
            self.path.clone()
        }
    }

    /// A fake install: files with the right names. `python.exe` is not a
    /// valid executable, so finding it must never run it.
    fn fake_install(folder: &Path, minor: u8) {
        fs::create_dir_all(folder.join("Lib").join("site-packages")).expect("dirs");
        fs::create_dir_all(folder.join("Lib").join("test")).expect("dirs");
        fs::create_dir_all(folder.join("Lib").join("json").join("tests")).expect("dirs");
        fs::create_dir_all(folder.join("Lib").join("__pycache__")).expect("dirs");
        fs::create_dir_all(folder.join("DLLs")).expect("dirs");
        fs::write(folder.join("python.exe"), vec![b'M'; 10 * 1024]).expect("exe");
        fs::write(folder.join(format!("python3{minor}.dll")), b"dll").expect("dll");
        fs::write(folder.join("python3.dll"), b"dll3").expect("dll3");
        fs::write(folder.join("LICENSE.txt"), b"PSF License").expect("licence");
        fs::write(folder.join("Lib").join("os.py"), b"# os").expect("os.py");
        fs::write(
            folder.join("Lib").join("json").join("__init__.py"),
            b"# json",
        )
        .expect("json");
        fs::write(
            folder.join("Lib").join("json").join("tests").join("t.py"),
            b"x",
        )
        .expect("t");
        fs::write(
            folder.join("Lib").join("site-packages").join("evil.py"),
            b"x",
        )
        .expect("sp");
        fs::write(folder.join("Lib").join("test").join("t.py"), b"x").expect("test");
        fs::write(folder.join("Lib").join("__pycache__").join("os.pyc"), b"x").expect("pyc");
        fs::write(folder.join("DLLs").join("_ctypes.pyd"), b"pyd").expect("pyd");
        fs::write(folder.join("DLLs").join("tcl86t.dll"), b"tcl").expect("tcl");
        fs::write(folder.join("DLLs").join("_tkinter.pyd"), b"tk").expect("tk");
    }

    fn install_in(parent: &Path, name: &str, minor: u8) -> PathBuf {
        let folder = parent.join(name);
        fake_install(&folder, minor);
        folder
    }

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    fn found_through_the_registry_the_known_folders_and_path() {
        let root = tmp();
        let a = install_in(root.path(), "a", 13);
        let found = find_with(&FakeEnv {
            registry: vec![a.clone()],
            ..FakeEnv::default()
        })
        .expect("registry");
        assert_eq!(found.root, a);
        assert_eq!(found.exe, a.join("python.exe"));
        assert_eq!(found.version, (3, 13));

        let found = find_with(&FakeEnv {
            known: vec![a.clone()],
            ..FakeEnv::default()
        })
        .expect("known folders");
        assert_eq!(found.root, a);

        let found = find_with(&FakeEnv {
            path: vec![a.clone()],
            ..FakeEnv::default()
        })
        .expect("PATH");
        assert_eq!(found.root, a);
        assert!(find_with(&FakeEnv::default()).is_none());
    }

    #[test]
    fn the_registry_comes_before_known_folders_before_path() {
        let root = tmp();
        let reg = install_in(root.path(), "reg", 11);
        let known = install_in(root.path(), "known", 13);
        let path = install_in(root.path(), "path", 13);
        let found = find_with(&FakeEnv {
            registry: vec![reg.clone()],
            known: vec![known.clone()],
            path: vec![path.clone()],
        })
        .expect("found");
        assert_eq!(
            found.root, reg,
            "an older registry entry still wins the order"
        );
        let found = find_with(&FakeEnv {
            known: vec![known.clone()],
            path: vec![path],
            ..FakeEnv::default()
        })
        .expect("found");
        assert_eq!(found.root, known);
    }

    #[test]
    fn the_highest_registry_version_wins() {
        let root = tmp();
        let old = install_in(root.path(), "old", 12);
        let new = install_in(root.path(), "new", 13);
        let found = find_with(&FakeEnv {
            registry: vec![old, new.clone()],
            ..FakeEnv::default()
        })
        .expect("found");
        assert_eq!(found.root, new);
        assert_eq!(found.version, (3, 13));
    }

    #[test]
    fn the_store_alias_a_venv_an_empty_exe_and_old_versions_are_refused() {
        let root = tmp();
        // The Microsoft Store alias: a WindowsApps component.
        let store = install_in(&root.path().join("WindowsApps"), "py", 13);
        assert!(valid_install(&store).is_none());
        let store_upper = install_in(&root.path().join("windowsapps"), "py", 13);
        assert!(valid_install(&store_upper).is_none());

        // A virtual environment: pyvenv.cfg in the folder or its parent.
        let venv = install_in(root.path(), "venv-in", 13);
        fs::write(venv.join("pyvenv.cfg"), b"home = x").expect("cfg");
        assert!(valid_install(&venv).is_none());
        let outer = root.path().join("outer");
        fs::create_dir_all(&outer).expect("outer");
        fs::write(outer.join("pyvenv.cfg"), b"home = x").expect("cfg");
        let inner = install_in(&outer, "Scripts", 13);
        assert!(valid_install(&inner).is_none());

        // An empty python.exe (and one under the size floor).
        let empty = install_in(root.path(), "empty", 13);
        fs::write(empty.join("python.exe"), b"").expect("empty");
        assert!(valid_install(&empty).is_none());
        let small = install_in(root.path(), "small", 13);
        fs::write(small.join("python.exe"), vec![0u8; 100]).expect("small");
        assert!(valid_install(&small).is_none());

        // Python 3.9 and no DLL at all.
        let old = install_in(root.path(), "old", 13);
        fs::remove_file(old.join("python313.dll")).expect("rm");
        fs::write(old.join("python39.dll"), b"dll").expect("39");
        assert!(valid_install(&old).is_none());
        let none = install_in(root.path(), "nodll", 13);
        fs::remove_file(none.join("python313.dll")).expect("rm");
        assert!(valid_install(&none).is_none());

        // No standard library, and a relative path.
        let no_lib = install_in(root.path(), "nolib", 13);
        fs::remove_file(no_lib.join("Lib").join("os.py")).expect("rm");
        assert!(valid_install(&no_lib).is_none());
        assert!(valid_install(Path::new("relative/python")).is_none());
    }

    #[test]
    fn two_path_entries_the_first_invalid_the_second_valid() {
        let root = tmp();
        let bad = install_in(root.path(), "bad", 13);
        fs::write(bad.join("python.exe"), b"").expect("empty");
        let good = install_in(root.path(), "good", 12);
        let found = find_with(&FakeEnv {
            path: vec![root.path().join("missing"), bad, good.clone()],
            ..FakeEnv::default()
        })
        .expect("found");
        assert_eq!(found.root, good);
    }

    #[test]
    fn the_first_valid_path_entry_wins_even_with_a_lower_version() {
        let root = tmp();
        let first = install_in(root.path(), "first", 11);
        let second = install_in(root.path(), "second", 13);
        let found = find_with(&FakeEnv {
            path: vec![first.clone(), second],
            ..FakeEnv::default()
        })
        .expect("found");
        assert_eq!(found.root, first);
    }

    #[test]
    fn finding_never_runs_what_it_finds() {
        // `python.exe` is 10 KiB of "M": not a program. Finding it must still
        // work, which it only can if nothing is executed.
        let root = tmp();
        let a = install_in(root.path(), "a", 13);
        assert!(find_with(&FakeEnv {
            path: vec![a],
            ..FakeEnv::default()
        })
        .is_some());
    }

    #[test]
    fn the_runtime_copy_leaves_out_site_packages_tests_tk_and_pycache() {
        let root = tmp();
        let a = install_in(root.path(), "a", 13);
        let install = valid_install(&a).expect("valid");
        let dest = root.path().join("runtime");
        let runtime = prepare_runtime(&install, &dest).expect("prepare");
        assert_eq!(runtime.version, "3.13");
        assert_eq!(runtime.dir, dest.join("python-3.13"));
        assert_eq!(runtime.exe, runtime.dir.join("python.exe"));
        let dir = &runtime.dir;
        assert!(dir.join("python.exe").is_file());
        assert!(dir.join("python313.dll").is_file());
        assert!(dir.join("python3.dll").is_file());
        assert_eq!(
            fs::read(dir.join("LICENSE.txt")).expect("licence"),
            b"PSF License"
        );
        assert!(dir.join("Lib").join("os.py").is_file());
        assert!(dir.join("Lib").join("json").join("__init__.py").is_file());
        assert!(dir.join("DLLs").join("_ctypes.pyd").is_file());
        for gone in [
            dir.join("Lib").join("site-packages"),
            dir.join("Lib").join("test"),
            dir.join("Lib").join("json").join("tests"),
            dir.join("Lib").join("__pycache__"),
            dir.join("DLLs").join("tcl86t.dll"),
            dir.join("DLLs").join("_tkinter.pyd"),
        ] {
            assert!(!gone.exists(), "{gone:?} must not be copied");
        }
        // The person's install is untouched.
        assert!(a.join("Lib").join("site-packages").join("evil.py").exists());
    }

    #[test]
    fn prepare_is_idempotent_and_recopies_when_the_source_changes() {
        let root = tmp();
        let a = install_in(root.path(), "a", 13);
        let install = valid_install(&a).expect("valid");
        let dest = root.path().join("runtime");
        let bounds = Bounds {
            files: MAX_COPY_FILES,
            bytes: MAX_COPY_BYTES,
        };
        let (runtime, copied) = prepare_with(&install, &dest, bounds).expect("first");
        assert!(copied);
        // A file only the copy has: a second call must not touch the folder.
        fs::write(runtime.dir.join("sentinel"), b"s").expect("sentinel");
        let (_, copied) = prepare_with(&install, &dest, bounds).expect("second");
        assert!(!copied, "the second call does not copy again");
        assert!(runtime.dir.join("sentinel").exists());
        // A changed source DLL (size) makes the marker stale: copy again.
        fs::write(a.join("python313.dll"), b"a much longer dll now").expect("dll");
        let (_, copied) = prepare_with(&install, &dest, bounds).expect("third");
        assert!(copied);
        assert!(!runtime.dir.join("sentinel").exists());
        assert!(runtime.dir.join(READY).exists());
    }

    #[test]
    fn prepare_refuses_too_many_files_and_leaves_no_temporary_folder() {
        let root = tmp();
        let a = install_in(root.path(), "a", 13);
        let install = valid_install(&a).expect("valid");
        let dest = root.path().join("runtime");
        let counter = AtomicUsize::new(0);
        for bounds in [
            Bounds {
                files: 3,
                bytes: MAX_COPY_BYTES,
            },
            Bounds {
                files: MAX_COPY_FILES,
                bytes: 5,
            },
        ] {
            let result = prepare_with(&install, &dest, bounds);
            assert_eq!(result.unwrap_err(), SandboxError::Io);
            counter.fetch_add(1, Ordering::Relaxed);
            let leftovers: Vec<_> = fs::read_dir(&dest)
                .map(|entries| entries.flatten().map(|e| e.file_name()).collect())
                .unwrap_or_default();
            assert!(leftovers.is_empty(), "left behind: {leftovers:?}");
        }
        assert_eq!(counter.load(Ordering::Relaxed), 2);
        assert!(!dest.join("python-3.13").exists());
    }

    #[test]
    fn prepare_refuses_a_source_without_its_dll_or_a_bad_version() {
        let root = tmp();
        let a = install_in(root.path(), "a", 13);
        let mut install = valid_install(&a).expect("valid");
        let dest = root.path().join("runtime");
        install.version = (3, 9);
        assert_eq!(
            prepare_runtime(&install, &dest).unwrap_err(),
            SandboxError::Io
        );
        install.version = (2, 13);
        assert_eq!(
            prepare_runtime(&install, &dest).unwrap_err(),
            SandboxError::Io
        );
        install.version = (3, 13);
        fs::remove_file(a.join("python313.dll")).expect("rm");
        assert_eq!(
            prepare_runtime(&install, &dest).unwrap_err(),
            SandboxError::Io
        );
    }

    #[test]
    fn safe_names_are_single_normal_components() {
        for good in ["os.py", "a b", "..x", "x.."] {
            assert!(safe_name(std::ffi::OsStr::new(good)), "{good}");
        }
        for bad in ["..", ".", "a/b", "", "/abs"] {
            assert!(!safe_name(std::ffi::OsStr::new(bad)), "{bad}");
        }
        // A backslash separates components only on Windows.
        assert_eq!(safe_name(std::ffi::OsStr::new("a\\b")), !cfg!(windows));
    }
}
