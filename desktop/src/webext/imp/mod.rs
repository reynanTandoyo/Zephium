//! The shared desktop implementation: the registry on disk and handing extensions
//! to the shell.

mod install;
mod response;
mod updates;

pub(in crate::webext) use install::{
    choose_file, confirm, discard, prepare, prepare_file, review_update, take_pending,
};
pub(in crate::webext) use updates::start_updates;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use zephium_app::{Handle, WebExtensionStatus};
use zephium_core::ids::{ExtensionInstallId, ItemId, ProfileId};
use zephium_core::ports::engine::WebExtensionLoad;
use zephium_webext::limits::{self, Platform};
use zephium_webext::manifest::Manifest;
use zephium_webext::{archive, crx, permissions, ExtensionId};

use super::{
    Access, AccessResult, Entry, ManagerChoice, ManagerPrefs, Original, Registry, WebExtensionView,
    WebExtensions,
};

// Publication, registry joins and pruning share one process-wide lease,
// including the background update coordinator's WebExtensions instance.
static PUBLICATION: std::sync::Mutex<()> = std::sync::Mutex::new(());
static RESTORE_FINISHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RETRYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PREPARING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static DEFER_PRUNE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct NativePreparation {
    baseline: Vec<u8>,
    loads: Vec<WebExtensionLoad>,
    failures: Vec<(ExtensionInstallId, String)>,
    changed: bool,
    // Prevent pruning the newly published tree until registry/native admission.
    _preparing: Preparing,
    retry: Option<ExtensionInstallId>,
}

struct RestoreFinished;
impl Drop for RestoreFinished {
    fn drop(&mut self) {
        RESTORE_FINISHED.store(true, std::sync::atomic::Ordering::Release);
    }
}

struct Retrying;
impl Drop for Retrying {
    fn drop(&mut self) {
        RETRYING.store(false, std::sync::atomic::Ordering::Release);
    }
}

struct Preparing;
impl Drop for Preparing {
    fn drop(&mut self) {
        PREPARING.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

const MAX_PACKAGE_BYTES: u64 = 256 * 1024 * 1024;

mod platform;
use platform::{compat_revision, prepare_package};

impl WebExtensions {
    fn packages(&self, id: &str) -> PathBuf {
        self.root.join("packages").join(id)
    }

    fn registry_path(&self, profile: ProfileId) -> PathBuf {
        self.root.join("profiles").join(format!("{profile}.json"))
    }

    fn registry(&self, profile: ProfileId) -> Registry {
        std::fs::read(self.registry_path(profile))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    #[cfg(test)]
    fn save(&self, profile: ProfileId, registry: &Registry) -> Result<(), String> {
        let _registry_io = zephium_core::extensions::REGISTRY_IO
            .lock()
            .map_err(|_| "Extension state is unavailable.")?;
        self.save_unlocked(profile, registry)
    }

    fn save_new(
        &self,
        profile: ProfileId,
        registry: &Registry,
        ticket: &zephium_core::extensions::ExtensionPublicationTicket,
    ) -> Result<(), String> {
        let root =
            std::fs::canonicalize(&self.root).map_err(|_| "The extension profile was removed.")?;
        let _registry_io = zephium_core::extensions::REGISTRY_IO
            .lock()
            .map_err(|_| "Extension state is unavailable.")?;
        if !ticket.allows(&root, profile) {
            return Err("The extension profile was removed.".into());
        }
        self.save_unlocked(profile, registry)
    }

    fn save_existing(&self, profile: ProfileId, registry: &Registry) -> Result<(), String> {
        if self.save_holder(profile, registry)? {
            Ok(())
        } else {
            Err("The extension profile was removed.".into())
        }
    }

    fn save_holder(&self, profile: ProfileId, registry: &Registry) -> Result<bool, String> {
        let _registry_io = zephium_core::extensions::REGISTRY_IO
            .lock()
            .map_err(|_| "Extension state is unavailable.")?;
        match std::fs::metadata(self.registry_path(profile)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.to_string()),
            Ok(metadata) if !metadata.is_file() => {
                return Err("Extension registry is unavailable.".into())
            }
            Ok(_) => {}
        }
        self.save_unlocked(profile, registry)?;
        Ok(true)
    }

    fn save_unlocked(&self, profile: ProfileId, registry: &Registry) -> Result<(), String> {
        let path = self.registry_path(profile);
        let parent = path.parent().ok_or("invalid registry path")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let temporary = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(registry).map_err(|e| e.to_string())?;
        std::fs::write(&temporary, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&temporary, &path).map_err(|e| e.to_string())
    }

    fn profiles(&self) -> Vec<ProfileId> {
        std::fs::read_dir(self.root.join("profiles"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                ProfileId::parse(name.strip_suffix(".json")?)
            })
            .collect()
    }

    /// Hands a profile's enabled extensions to the shell, rebuilding any
    /// package prepared by an older compatibility layer.
    fn load(
        &self,
        entry: &Entry,
        install: ExtensionInstallId,
        start_background: bool,
    ) -> WebExtensionLoad {
        WebExtensionLoad {
            install,
            extension_id: entry.id.clone(),
            root: self.packages(&entry.id).join(&entry.package),
            permissions: entry.permissions.clone(),
            external_native_messaging:
                zephium_webext::permissions::external_native_messaging_allowed(
                    &entry.reviewed_permissions,
                    entry.publisher_verified,
                ) || (entry.publisher_verified && entry.native_messaging_granted),
            native_messaging_grantable: entry.publisher_verified,
            match_patterns: granted_sites(entry),
            start_background,
        }
    }

    /// Deletes package files no registry refers to: removed extensions,
    /// which are erased by the browser before their files go, and builds
    /// replaced by updates or compatibility-layer changes.
    fn prune(&self) {
        let root = self.root.clone();
        std::thread::spawn(move || {
            // Catalog icons ship with the frame now; older builds cached them here.
            let _ = std::fs::remove_dir_all(root.join("catalog-icons"));
            let Ok(_publication) = PUBLICATION.lock() else {
                return;
            };
            if PREPARING.load(std::sync::atomic::Ordering::Relaxed) != 0 {
                return;
            }
            if DEFER_PRUNE.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            let extensions = WebExtensions {
                root,
                state: std::sync::Mutex::new(None),
            };
            let mut kept: HashMap<String, Vec<String>> = HashMap::new();
            for profile in extensions.profiles() {
                for entry in extensions.registry(profile).extensions {
                    let files = kept.entry(entry.id.clone()).or_default();
                    files.push(entry.package.clone());
                    let source = if entry.source.is_empty() {
                        &entry.version
                    } else {
                        &entry.source
                    };
                    for original in ["crx", "zip", "src"] {
                        files.push(format!("{source}.{original}"));
                    }
                }
            }
            prune_packages(&extensions.root.join("packages"), &kept);
        });
    }

    fn apply(&self, shell: &Handle, profile: ProfileId, registry: &mut Registry) {
        let callback = shell.callback_handle();
        let _ = self.apply_with(
            profile,
            registry,
            || callback.is_accepting_commands(),
            |command| callback.dispatch(command),
        );
    }

    fn apply_with(
        &self,
        profile: ProfileId,
        registry: &mut Registry,
        active: impl Fn() -> bool,
        dispatch: impl FnOnce(zephium_app::Command) -> bool,
    ) -> bool {
        if !active() {
            return false;
        }
        let Some(prepared) = self.prepare_profile(profile, registry, None) else {
            return false;
        };
        self.commit_prepared(profile, registry, prepared, active, dispatch)
    }

    fn prepare_profile(
        &self,
        profile: ProfileId,
        registry: &mut Registry,
        expected_install: Option<ExtensionInstallId>,
    ) -> Option<NativePreparation> {
        let preparing = {
            let _publication = PUBLICATION.lock().ok()?;
            PREPARING
                .fetch_update(
                    std::sync::atomic::Ordering::Relaxed,
                    std::sync::atomic::Ordering::Relaxed,
                    |count| count.checked_add(1),
                )
                .ok()?;
            Preparing
        };
        let baseline = std::fs::read(self.registry_path(profile)).ok()?;
        *registry = serde_json::from_slice(&baseline).ok()?;
        if expected_install.is_some_and(|install| {
            !registry.extensions.iter().any(|entry| {
                entry.enabled && ExtensionInstallId::parse(&entry.install) == Some(install)
            })
        }) {
            return None;
        }
        let (loads, failures, changed) = self.native_loads(profile, registry);
        Some(NativePreparation {
            baseline,
            loads,
            failures,
            changed,
            _preparing: preparing,
            retry: expected_install,
        })
    }

    fn commit_prepared(
        &self,
        profile: ProfileId,
        registry: &Registry,
        prepared: NativePreparation,
        active: impl Fn() -> bool,
        dispatch: impl FnOnce(zephium_app::Command) -> bool,
    ) -> bool {
        // Preparation owns no profile lifetime. A delete or a newer grant,
        // disable or uninstall wins while archives are rebuilt off-thread.
        let Ok(_publication) = PUBLICATION.lock() else {
            return false;
        };
        let Ok(_registry_io) = zephium_core::extensions::REGISTRY_IO.lock() else {
            return false;
        };
        if !active()
            || std::fs::read(self.registry_path(profile)).ok().as_deref()
                != Some(prepared.baseline.as_slice())
        {
            return false;
        }
        if prepared.changed && self.save_unlocked(profile, registry).is_err() {
            eprintln!("extensions: could not commit prepared packages; cache cleanup deferred");
            DEFER_PRUNE.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        drop(_registry_io);
        dispatch(zephium_app::Command::SetWebExtensions {
            profile,
            extensions: prepared.loads,
            failures: prepared.failures,
            retry: prepared.retry,
        })
    }

    fn native_loads(
        &self,
        profile: ProfileId,
        registry: &mut Registry,
    ) -> (
        Vec<WebExtensionLoad>,
        Vec<(ExtensionInstallId, String)>,
        bool,
    ) {
        let mut changed = false;
        let mut loads = Vec::new();
        let mut failures = Vec::new();
        for entry in registry.extensions.iter_mut() {
            // Disabled packages are prepared with their current grants when
            // explicitly enabled, rather than during startup.
            if !entry.enabled {
                continue;
            }
            let revision = compat_revision(&entry.access);
            let too_deep = match self.too_deep(entry) {
                Ok(too_deep) => too_deep,
                Err(error) => {
                    push_failure(&mut failures, entry, error);
                    continue;
                }
            };
            if too_deep
                || entry.compat != revision
                || entry.source.is_empty()
                || entry.prepared_digest.is_empty()
            {
                match self.rebuild(profile, entry, &revision) {
                    Ok(()) => changed = true,
                    Err(error) => {
                        eprintln!("extensions: could not rebuild {}: {error}", entry.id);
                        push_failure(&mut failures, entry, "The extension package could not be prepared. Retry, or reinstall it from its original source.".into());
                        continue;
                    }
                }
            }
            if !entry.enabled {
                continue;
            }
            let Some(install) = ExtensionInstallId::parse(&entry.install) else {
                continue;
            };
            let start_background = entry.started != revision;
            if start_background {
                entry.started = revision.clone();
                changed = true;
            }
            loads.push(self.load(entry, install, start_background));
        }
        (loads, failures, changed)
    }

    /// Whether a package sits too deep for WebView2 to load and must be
    /// republished under a short name; only one published under a long name,
    /// before names were shortened, can be. An error says why it can't load
    /// even so, as when the profile's data has moved somewhere deeper.
    fn too_deep(&self, entry: &Entry) -> Result<bool, String> {
        if !cfg!(target_os = "windows") {
            return Ok(false);
        }
        let packages = self.packages(&entry.id);
        // A missing tree fails its load the usual way.
        let Ok(longest) =
            zephium_webext::windows::longest_relative_path(&packages.join(&entry.package))
        else {
            return Ok(false);
        };
        republish_for_depth(&packages, &entry.package, longest)
    }

    fn rebuild(
        &self,
        _profile: ProfileId,
        entry: &mut Entry,
        revision: &str,
    ) -> Result<(), String> {
        use zephium_webext::package::{publish_directory, tree_digest};
        let packages = self.packages(&entry.id);
        let key = if entry.source.is_empty() {
            &entry.version
        } else {
            &entry.source
        };
        let original_path = |kind: &str| packages.join(format!("{key}.{kind}"));
        let original = if original_path("crx").is_file() {
            Original::Crx(std::fs::read(original_path("crx")).map_err(|e| e.to_string())?)
        } else if original_path("zip").is_file() {
            Original::Zip(std::fs::read(original_path("zip")).map_err(|e| e.to_string())?)
        } else {
            Original::Folder(original_path("src"))
        };
        if !entry.sideloaded && !matches!(original, Original::Crx(_)) {
            return Err(
                "The verified Store package is unavailable; review its signed update again.".into(),
            );
        }
        let source = install::original_identity(&original)?;
        if !entry.source.is_empty() && entry.source != source {
            return Err("The original package identity changed.".into());
        }
        // A package rebuild must not recreate a deleted profile's staging.
        // TempDir also cleans abandoned/failed work without a profile lease.
        std::fs::create_dir_all(&packages).map_err(|error| error.to_string())?;
        let temporary = tempfile::Builder::new()
            .prefix(".rebuild-")
            .tempdir_in(&packages)
            .map_err(|error| error.to_string())?;
        let staged = temporary.path().join("package");
        let result = (|| {
            let limits = archive::Limits::default();
            match &original {
                Original::Crx(bytes) => {
                    let expected = ExtensionId::parse(&entry.id).ok_or("invalid extension id")?;
                    let verified =
                        crx::verify(bytes, Some(&expected)).map_err(|e| e.to_string())?;
                    archive::extract(verified.zip, &staged, &limits).map_err(|e| e.to_string())?;
                    platform::record_signed_key(&staged, verified.public_key)?;
                }
                Original::Zip(bytes) => {
                    archive::extract(bytes, &staged, &limits).map_err(|e| e.to_string())?;
                }
                Original::Folder(path) => {
                    archive::copy_dir(path, &staged, &limits).map_err(|e| e.to_string())?;
                }
            }
            let manifest = Manifest::load(&staged).map_err(|error| error.to_string())?;
            if manifest.version() != Some(entry.version.as_str()) {
                return Err("The original package version changed.".into());
            }
            let reviewed_permissions = (!entry.sideloaded).then(|| {
                manifest
                    .permissions()
                    .into_iter()
                    .filter(|permission| entry.permissions.contains(permission))
                    .collect::<Vec<_>>()
            });
            prepare_package(&staged, &entry.access)?;
            let prepared_digest = tree_digest(&staged).map_err(|e| e.to_string())?;
            let package =
                zephium_webext::package::publication_identity(&source, revision, &prepared_digest);
            install::keep_original(&packages, &source, &original)?;
            publish_directory(&staged, &packages.join(&package)).map_err(|e| e.to_string())?;
            entry.package = package;
            entry.source = source;
            entry.prepared_digest = prepared_digest;
            entry.compat = revision.to_owned();
            if let Some(reviewed_permissions) = reviewed_permissions {
                entry.reviewed_permissions = reviewed_permissions;
                entry.publisher_verified = true;
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_dir_all(staged);
        }
        result
    }
}

fn push_failure(failures: &mut Vec<(ExtensionInstallId, String)>, entry: &Entry, message: String) {
    if failures.len() < zephium_core::extensions::MAX_EXTENSION_INSTALLS_PER_PROFILE {
        if let Some(install) = ExtensionInstallId::parse(&entry.install) {
            failures.push((install, message));
        }
    }
}

/// Whether a package published as `package` under `packages`, its longest file
/// path inside being `longest`, loads where it is; if not, whether a short name
/// would make it (`true`, to republish) or why nothing will (the error).
fn republish_for_depth(packages: &Path, package: &str, longest: usize) -> Result<bool, String> {
    use zephium_webext::package::{is_long_publication, publication_identity};
    use zephium_webext::windows::path_budget;
    let Err(refusal) = path_budget(&packages.join(package), longest) else {
        return Ok(false);
    };
    // A short name is as short as one gets.
    if !is_long_publication(package) {
        return Err(refusal);
    }
    path_budget(&packages.join(publication_identity("", "", "")), longest)?;
    Ok(true)
}

#[cfg(test)]
#[test]
fn a_package_past_the_path_limit_is_republished_only_where_a_short_name_fits() {
    use zephium_webext::package::publication_identity;
    use zephium_webext::windows::MAX_LOADABLE_PATH;
    let packages = Path::new(r"C:\Users\user\AppData\Roaming\app.zephium\webext\packages\ext");
    let short = publication_identity("crx-a", "windows-1", "digest");
    let long = format!("pkg-{}", "0".repeat(64));
    let root_len = |name: &str| packages.join(name).to_string_lossy().encode_utf16().count();
    // The longest path that still loads under a short name.
    let fits_short = MAX_LOADABLE_PATH - root_len(&short) - 1;
    assert_eq!(republish_for_depth(packages, &short, fits_short), Ok(false));
    assert_eq!(republish_for_depth(packages, &long, fits_short), Ok(true));
    assert_eq!(
        republish_for_depth(packages, &long, fits_short - 48),
        Ok(false)
    );
    // Too deep even for a short name: it says so rather than loading nothing.
    let refused = republish_for_depth(packages, &short, fits_short + 1).unwrap_err();
    assert!(refused.contains("can't load on Windows"), "{refused}");
    assert!(republish_for_depth(packages, &long, fits_short + 1).is_err());
}

/// The sites an extension is granted under the user's access choice.
fn granted_sites(entry: &Entry) -> Vec<String> {
    match &entry.access {
        Access::All => entry.hosts.clone(),
        Access::Click => Vec::new(),
        Access::Sites { sites } => sites
            .iter()
            .flat_map(|site| [format!("*://{site}/*"), format!("*://*.{site}/*")])
            .collect(),
    }
}

/// A site as the user typed it, reduced to its host: `https://www.x.com/a`
/// becomes `www.x.com`.
fn site_host(site: &str) -> Option<String> {
    let site = site.trim();
    let site = site.split_once("://").map_or(site, |(_, rest)| rest);
    let host = site.split(['/', '?', '#']).next()?.split(':').next()?;
    let host = host.trim_start_matches("*.").to_ascii_lowercase();
    let valid = !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-');
    valid.then_some(host)
}

#[cfg(test)]
mod manager_choice_tests {
    use super::*;

    fn installed(id: &str) -> Entry {
        Entry {
            install: String::new(),
            id: id.to_owned(),
            name: id.to_owned(),
            version: "1.0.0".to_owned(),
            description: String::new(),
            enabled: false,
            package: "package".to_owned(),
            source: String::new(),
            prepared_digest: String::new(),
            compat: String::new(),
            started: String::new(),
            permissions: Vec::new(),
            reviewed_permissions: Vec::new(),
            publisher_verified: false,
            native_messaging_granted: false,
            hosts: Vec::new(),
            icon: None,
            held_update: None,
            access: Access::All,
            sideloaded: false,
            pinned: false,
            hidden: false,
        }
    }

    fn choice(managers: &[&str], default: Option<&str>, sites: &[(&str, &str)]) -> ManagerChoice {
        ManagerChoice {
            managers: managers.iter().map(|id| (*id).to_owned()).collect(),
            default: default.map(str::to_owned),
            sites: sites
                .iter()
                .map(|(site, id)| ((*site).to_owned(), (*id).to_owned()))
                .collect(),
        }
    }

    fn webext_in(root: &tempfile::TempDir) -> WebExtensions {
        WebExtensions {
            root: root.path().to_owned(),
            state: Default::default(),
        }
    }

    #[test]
    fn the_saved_choice_is_read_back_as_it_was_written() {
        let root = tempfile::tempdir().unwrap();
        let profile = ProfileId::from(4);
        let extensions = webext_in(&root);
        let registry = Registry {
            extensions: vec![installed("bw"), installed("kee")],
            ..Default::default()
        };
        extensions.save(profile, &registry).unwrap();
        execute_choice(
            root.path().to_owned(),
            profile,
            choice(&["kee", "bw"], Some("bw"), &[("example.com", "kee")]),
            || true,
            |_| true,
        )
        .unwrap();
        let read = read_saved_choice(&extensions, profile).unwrap();
        assert_eq!(read.managers, vec!["bw", "kee"]);
        assert_eq!(read.default.as_deref(), Some("bw"));
        assert_eq!(
            read.sites,
            BTreeMap::from([("example.com".to_owned(), "kee".to_owned())])
        );
    }

    #[test]
    fn no_registry_or_no_choice_reads_as_an_empty_choice() {
        let root = tempfile::tempdir().unwrap();
        let extensions = webext_in(&root);
        let read = read_saved_choice(&extensions, ProfileId::from(5)).unwrap();
        assert!(read.managers.is_empty() && read.default.is_none() && read.sites.is_empty());
        let profile = ProfileId::from(6);
        let file = extensions.registry_path(profile);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, br#"{"extensions":[]}"#).unwrap();
        let read = read_saved_choice(&extensions, profile).unwrap();
        assert!(read.managers.is_empty() && read.default.is_none() && read.sites.is_empty());
    }

    #[test]
    fn an_unreadable_registry_is_refused_instead_of_read_as_empty() {
        let root = tempfile::tempdir().unwrap();
        let profile = ProfileId::from(7);
        let extensions = webext_in(&root);
        let file = extensions.registry_path(profile);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"{ not json").unwrap();
        assert!(read_saved_choice(&extensions, profile).is_err());
    }

    #[test]
    fn a_valid_choice_is_sorted_canonical_and_keeps_saved_access() {
        let installed = [installed("bw"), installed("kee")];
        let current = ManagerPrefs {
            saved_access: BTreeMap::from([("kee".to_owned(), Access::Click)]),
            ..Default::default()
        };
        let stored = checked_choice(
            &choice(
                &["kee", "bw", "bw"],
                Some("bw"),
                &[("https://WWW.Example.com/login", "kee")],
            ),
            &installed,
            &current,
        )
        .unwrap();
        assert_eq!(stored.managers, vec!["bw", "kee"]);
        assert_eq!(stored.default.as_deref(), Some("bw"));
        assert_eq!(
            stored.sites,
            BTreeMap::from([("www.example.com".to_owned(), "kee".to_owned())])
        );
        assert_eq!(stored.saved_access, current.saved_access);
    }

    #[test]
    fn a_choice_naming_too_much_or_something_unknown_is_refused() {
        let installed = [installed("bw")];
        let current = ManagerPrefs::default();
        let too_many_managers = ManagerChoice {
            managers: (0..17).map(|n| format!("m{n}")).collect(),
            ..Default::default()
        };
        assert_eq!(
            checked_choice(&too_many_managers, &installed, &current).unwrap_err(),
            "Invalid request."
        );
        let too_many_sites = ManagerChoice {
            managers: vec!["bw".to_owned()],
            sites: (0..65)
                .map(|n| (format!("s{n}.example.com"), "bw".to_owned()))
                .collect(),
            ..Default::default()
        };
        assert_eq!(
            checked_choice(&too_many_sites, &installed, &current).unwrap_err(),
            "Invalid request."
        );
        assert_eq!(
            checked_choice(&choice(&["gone"], None, &[]), &installed, &current).unwrap_err(),
            "That extension isn't installed."
        );
        assert_eq!(
            checked_choice(&choice(&["bw"], Some("kee"), &[]), &installed, &current).unwrap_err(),
            "Invalid request."
        );
        assert_eq!(
            checked_choice(
                &choice(&["bw"], None, &[("example.com", "kee")]),
                &installed,
                &current
            )
            .unwrap_err(),
            "Invalid request."
        );
        assert_eq!(
            checked_choice(
                &choice(
                    &["bw"],
                    None,
                    &[("Example.com", "bw"), ("example.com", "bw")]
                ),
                &installed,
                &current
            )
            .unwrap_err(),
            "Invalid request."
        );
    }

    #[test]
    fn a_site_is_reduced_to_its_host_and_non_hosts_are_refused() {
        assert_eq!(
            checked_site("https://www.Example.com/a?b").unwrap(),
            "www.example.com"
        );
        for site in [
            "*.example.com",
            "example",
            "exa mple.com",
            "",
            "bad/../x",
            "user@example.com",
        ] {
            assert!(checked_site(site).is_err(), "{site}");
        }
    }

    #[test]
    fn the_choice_is_written_to_the_registry_file_and_read_back() {
        let root = tempfile::tempdir().unwrap();
        let profile = ProfileId::from(1);
        let extensions = webext_in(&root);
        let registry = Registry {
            extensions: vec![installed("bw"), installed("kee")],
            ..Default::default()
        };
        extensions.save(profile, &registry).unwrap();
        execute_choice(
            root.path().to_owned(),
            profile,
            choice(&["kee", "bw"], Some("bw"), &[("example.com", "kee")]),
            || true,
            |_| true,
        )
        .unwrap();
        let read = extensions.registry(profile);
        assert_eq!(read.extensions.len(), 2);
        assert_eq!(read.prefs.managers, vec!["bw", "kee"]);
        assert_eq!(read.prefs.default.as_deref(), Some("bw"));
        assert_eq!(
            read.prefs.sites,
            BTreeMap::from([("example.com".to_owned(), "kee".to_owned())])
        );
    }

    #[test]
    fn a_registry_from_before_the_choice_loads_with_no_choice() {
        let root = tempfile::tempdir().unwrap();
        let profile = ProfileId::from(2);
        let extensions = webext_in(&root);
        let file = extensions.registry_path(profile);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, br#"{"extensions":[]}"#).unwrap();
        assert_eq!(extensions.registry(profile).prefs, ManagerPrefs::default());
        std::fs::write(&file, br#"{"extensions":[],"prefs":{"managers":["bw"]}}"#).unwrap();
        let read = extensions.registry(profile).prefs;
        assert_eq!(read.managers, vec!["bw"]);
        assert!(read.saved_access.is_empty());
    }

    #[test]
    fn saved_access_round_trips_through_the_registry_file() {
        let root = tempfile::tempdir().unwrap();
        let profile = ProfileId::from(3);
        let extensions = webext_in(&root);
        let saved = BTreeMap::from([(
            "bw".to_owned(),
            Access::Sites {
                sites: vec!["example.com".to_owned()],
            },
        )]);
        let registry = Registry {
            extensions: vec![installed("bw")],
            prefs: ManagerPrefs {
                managers: vec!["bw".to_owned()],
                saved_access: saved.clone(),
                ..Default::default()
            },
        };
        extensions.save(profile, &registry).unwrap();
        assert_eq!(extensions.registry(profile).prefs.saved_access, saved);
    }

    fn set_access_mode(
        extensions: &WebExtensions,
        profile: ProfileId,
        access: Access,
    ) -> Result<bool, String> {
        execute_mutation(
            extensions.root.clone(),
            profile,
            RegistryMutation::Access {
                id: "bw".to_owned(),
                access,
            },
            || true,
            |_| true,
        )
    }

    #[test]
    fn access_for_a_manager_the_choice_holds_is_saved_instead_of_applied() {
        let root = tempfile::tempdir().unwrap();
        let profile = ProfileId::from(4);
        let extensions = webext_in(&root);
        // Docs "Using several managers", rule 4: access is saved only while the
        // choice has replaced it. Here the choice gives example.com to kee, so
        // bw's list lost that site and its own list is held aside.
        let registry = Registry {
            extensions: vec![
                Entry {
                    access: limited(&["foo.com"]),
                    ..installed("bw")
                },
                Entry {
                    access: limited(&["example.com"]),
                    ..installed("kee")
                },
            ],
            prefs: ManagerPrefs {
                saved_access: BTreeMap::from([(
                    "bw".to_owned(),
                    limited(&["example.com", "foo.com"]),
                )]),
                ..prefs_for(&["bw", "kee"], &[("example.com", "kee")])
            },
        };
        extensions.save(profile, &registry).unwrap();
        let wanted = limited(&["example.com", "foo.com", "bar.com"]);
        assert_eq!(
            set_access_mode(&extensions, profile, wanted.clone()),
            Ok(true)
        );
        let read = extensions.registry(profile);
        // The new list is what is saved; the live list is that list without
        // the site the choice gave away.
        assert_eq!(read.prefs.saved_access["bw"], wanted);
        assert_eq!(read.extensions[0].access, limited(&["bar.com", "foo.com"]));
    }

    #[test]
    fn access_for_a_manager_the_choice_does_not_hold_is_applied_now() {
        let root = tempfile::tempdir().unwrap();
        let profile = ProfileId::from(5);
        let extensions = webext_in(&root);
        let registry = Registry {
            extensions: vec![installed("bw")],
            ..Default::default()
        };
        extensions.save(profile, &registry).unwrap();
        assert_eq!(
            set_access_mode(&extensions, profile, Access::Click),
            Ok(false)
        );
        let read = extensions.registry(profile);
        assert_eq!(read.extensions[0].access, Access::Click);
        assert!(read.prefs.saved_access.is_empty());
    }

    #[test]
    fn choices_answer_unavailable_off_windows() {
        if cfg!(target_os = "windows") {
            assert_eq!(choice_gate(), Ok(()));
        } else {
            assert_eq!(choice_gate(), Err(super::super::UNAVAILABLE.to_owned()));
        }
    }

    fn limited(list: &[&str]) -> Access {
        Access::Sites {
            sites: list.iter().map(|site| (*site).to_owned()).collect(),
        }
    }

    fn prefs_for(managers: &[&str], entries: &[(&str, &str)]) -> ManagerPrefs {
        ManagerPrefs {
            managers: managers.iter().map(|id| (*id).to_owned()).collect(),
            sites: entries
                .iter()
                .map(|(site, id)| ((*site).to_owned(), (*id).to_owned()))
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn only_a_named_manager_is_planned() {
        let prefs = prefs_for(&["bw"], &[]);
        assert_eq!(plan_for(&prefs, "kee", &Access::All), None);
        assert_eq!(
            plan_for(&prefs, "bw", &Access::All),
            Some(ManagerPlan {
                access: Access::All,
                saved_access: None,
            })
        );
    }

    #[test]
    fn a_default_on_its_own_changes_no_other_managers_access() {
        let prefs = ManagerPrefs {
            default: Some("bw".to_owned()),
            ..prefs_for(&["bw", "kee"], &[])
        };
        assert_eq!(
            plan_for(&prefs, "kee", &limited(&["a.com", "b.com"])),
            Some(ManagerPlan {
                access: limited(&["a.com", "b.com"]),
                saved_access: None,
            })
        );
    }

    #[test]
    fn a_site_entry_takes_the_site_off_other_limited_managers_only() {
        let prefs = prefs_for(&["bw", "kee"], &[("example.com", "kee")]);
        assert_eq!(
            plan_for(&prefs, "bw", &limited(&["example.com", "foo.com"])),
            Some(ManagerPlan {
                access: limited(&["foo.com"]),
                saved_access: Some(limited(&["example.com", "foo.com"])),
            })
        );
        assert_eq!(
            plan_for(&prefs, "kee", &limited(&["example.com"])),
            Some(ManagerPlan {
                access: limited(&["example.com"]),
                saved_access: None,
            })
        );
        assert_eq!(
            plan_for(&prefs, "bw", &Access::All),
            Some(ManagerPlan {
                access: Access::All,
                saved_access: None,
            })
        );
    }

    #[test]
    fn planned_sites_are_sorted_and_without_duplicates() {
        let prefs = prefs_for(&["bw", "kee"], &[("b.com", "kee")]);
        assert_eq!(
            plan_for(
                &prefs,
                "bw",
                &limited(&["c.com", "a.com", "b.com", "a.com"])
            ),
            Some(ManagerPlan {
                access: limited(&["a.com", "c.com"]),
                saved_access: Some(limited(&["c.com", "a.com", "b.com", "a.com"])),
            })
        );
    }

    #[test]
    fn saved_access_is_restored_when_the_entry_goes_and_never_overwritten() {
        let mut prefs = prefs_for(&["bw", "kee"], &[]);
        prefs
            .saved_access
            .insert("bw".to_owned(), limited(&["example.com", "foo.com"]));
        assert_eq!(
            plan_for(&prefs, "bw", &limited(&["foo.com"])),
            Some(ManagerPlan {
                access: limited(&["example.com", "foo.com"]),
                saved_access: None,
            })
        );
        let held = ManagerPrefs {
            sites: BTreeMap::from([("foo.com".to_owned(), "kee".to_owned())]),
            ..prefs.clone()
        };
        assert_eq!(
            plan_for(&held, "bw", &limited(&["foo.com"])),
            Some(ManagerPlan {
                access: limited(&["example.com"]),
                saved_access: Some(limited(&["example.com", "foo.com"])),
            })
        );
    }

    #[test]
    fn settling_narrows_a_limited_manager_and_gives_its_access_back() {
        let mut registry = Registry {
            extensions: vec![
                Entry {
                    access: limited(&["example.com", "foo.com"]),
                    ..installed("bw")
                },
                Entry {
                    access: limited(&["example.com"]),
                    ..installed("kee")
                },
            ],
            prefs: prefs_for(&["bw", "kee"], &[("example.com", "kee")]),
        };
        settle_choice(&mut registry);
        assert_eq!(registry.extensions[0].access, limited(&["foo.com"]));
        assert_eq!(registry.extensions[1].access, limited(&["example.com"]));
        assert_eq!(
            registry.prefs.saved_access,
            BTreeMap::from([("bw".to_owned(), limited(&["example.com", "foo.com"]))])
        );
        registry.prefs.sites.clear();
        settle_choice(&mut registry);
        assert_eq!(
            registry.extensions[0].access,
            limited(&["example.com", "foo.com"])
        );
        assert!(registry.prefs.saved_access.is_empty());
    }

    #[test]
    fn removing_a_manager_gives_the_others_their_access_back() {
        let root = tempfile::tempdir().unwrap();
        let profile = ProfileId::from(6);
        let extensions = webext_in(&root);
        let registry = Registry {
            extensions: vec![
                Entry {
                    access: limited(&["foo.com"]),
                    ..installed("bw")
                },
                Entry {
                    access: limited(&["example.com"]),
                    ..installed("kee")
                },
            ],
            prefs: ManagerPrefs {
                saved_access: BTreeMap::from([(
                    "bw".to_owned(),
                    limited(&["example.com", "foo.com"]),
                )]),
                ..prefs_for(&["bw", "kee"], &[("example.com", "kee")])
            },
        };
        extensions.save(profile, &registry).unwrap();
        execute_mutation(
            root.path().to_owned(),
            profile,
            RegistryMutation::Uninstall {
                id: "kee".to_owned(),
            },
            || true,
            |_| true,
        )
        .unwrap();
        let read = extensions.registry(profile);
        assert_eq!(read.extensions.len(), 1);
        assert_eq!(
            read.extensions[0].access,
            limited(&["example.com", "foo.com"])
        );
        assert_eq!(read.prefs.managers, vec!["bw"]);
        assert!(read.prefs.sites.is_empty());
        assert!(read.prefs.saved_access.is_empty());
    }
}

#[cfg(test)]
#[test]
fn sites_reduce_to_hosts() {
    assert_eq!(
        site_host("https://www.github.com/a?b").as_deref(),
        Some("www.github.com")
    );
    assert_eq!(site_host("*.example.com").as_deref(), Some("example.com"));
    assert_eq!(site_host("localhost:8080").as_deref(), Some("localhost"));
    assert_eq!(site_host("  "), None);
    assert_eq!(site_host("a b.com"), None);
}

fn prune_packages(packages: &Path, kept: &HashMap<String, Vec<String>>) {
    for extension in std::fs::read_dir(packages).into_iter().flatten().flatten() {
        let name = extension.file_name().to_string_lossy().into_owned();
        let Some(files) = kept.get(&name) else {
            let _ = std::fs::remove_dir_all(extension.path());
            continue;
        };
        for file in std::fs::read_dir(extension.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            if files.iter().any(|kept| file.file_name() == kept.as_str()) {
                continue;
            }
            let path = file.path();
            let _ = if path.is_dir() {
                std::fs::remove_dir_all(path)
            } else {
                std::fs::remove_file(path)
            };
        }
    }
}

#[cfg(test)]
#[test]
fn pruning_keeps_only_the_packages_registries_use() {
    let packages = tempfile::tempdir().unwrap();
    for path in ["kept/1.2-aaaa", "kept/1.1-aaaa", "removed/1.0-aaaa"] {
        std::fs::create_dir_all(packages.path().join(path)).unwrap();
    }
    for path in ["kept/1.2.crx", "kept/1.1.crx", "removed/1.0.crx"] {
        std::fs::write(packages.path().join(path), b"crx").unwrap();
    }
    let kept = HashMap::from([(
        "kept".to_string(),
        vec!["1.2-aaaa".to_string(), "1.2.crx".to_string()],
    )]);
    prune_packages(packages.path(), &kept);
    let mut left: Vec<_> = std::fs::read_dir(packages.path().join("kept"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["1.2-aaaa", "1.2.crx"]);
    assert!(!packages.path().join("removed").exists());
}

/// How many extensions are on and how many are installed, over every profile.
pub(in crate::webext) fn counts(extensions: &WebExtensions) -> (usize, usize) {
    extensions
        .profiles()
        .into_iter()
        .flat_map(|profile| extensions.registry(profile).extensions)
        .fold((0, 0), |(enabled, total), entry| {
            (enabled + usize::from(entry.enabled), total + 1)
        })
}

pub(in crate::webext) fn restore(extensions: &WebExtensions, shell: &zephium_app::CallbackHandle) {
    let _finished = RestoreFinished;
    for profile in extensions.profiles() {
        if !shell.is_accepting_commands() {
            break;
        }
        let mut registry = Registry::default();
        extensions.apply_with(
            profile,
            &mut registry,
            || shell.is_accepting_commands(),
            |command| shell.dispatch(command),
        );
    }
    extensions.prune();
}

pub(in crate::webext) async fn target(
    shell: &Handle,
    tab: Option<ItemId>,
) -> Result<zephium_app::WebExtensionTarget, String> {
    let receiver = shell.web_extension_target(tab);
    tauri::async_runtime::spawn_blocking(move || receiver.recv_timeout(Duration::from_secs(2)))
        .await
        .map_err(|_| "The browser is unavailable.")?
        .map_err(|_| "The browser did not respond.")?
        .ok_or_else(|| "Extensions can't be installed in this window.".to_owned())
}

pub(in crate::webext) fn publication_ticket(
    extensions: &WebExtensions,
    profile: ProfileId,
) -> Result<zephium_core::extensions::ExtensionPublicationTicket, String> {
    let root = std::fs::canonicalize(&extensions.root)
        .map_err(|_| "The extension profile was removed.")?;
    zephium_core::extensions::REGISTRY_IO
        .lock()
        .map_err(|_| "Extension state is unavailable.")?
        .register(root, profile)
        .ok_or_else(|| "Too many extension installations are pending.".into())
}

pub(in crate::webext) async fn list(
    shell: &Handle,
    extensions: &WebExtensions,
) -> Result<Vec<WebExtensionView>, String> {
    // Before the session exists there is nothing to list yet; the build
    // still supports extensions.
    let Ok(profile) = target(shell, None).await.map(|target| target.profile) else {
        return Ok(Vec::new());
    };
    // Sample before enqueueing the status read: a read ordered before startup
    // delivery still says starting and follows the existing refresh schedule.
    let restore_finished = RESTORE_FINISHED.load(std::sync::atomic::Ordering::Acquire);
    let receiver = shell.web_extension_status(profile);
    let status: HashMap<String, WebExtensionStatus> =
        tauri::async_runtime::spawn_blocking(move || receiver.recv_timeout(Duration::from_secs(2)))
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default()
            .into_iter()
            .map(|(install, status)| (install.to_string(), status))
            .collect();
    let root = extensions.root.clone();
    Ok(extensions
        .registry(profile)
        .extensions
        .into_iter()
        .map(|entry| {
            let (state, error) =
                extension_state(entry.enabled, status.get(&entry.install), restore_finished);
            let manifest =
                Manifest::load(&root.join("packages").join(&entry.id).join(&entry.package)).ok();
            let warnings = manifest
                .as_ref()
                .map(permissions::warnings)
                .unwrap_or_default();
            let limitations = manifest
                .as_ref()
                .map(|manifest| {
                    limits::limitations(manifest, &entry.reviewed_permissions, platform())
                })
                .unwrap_or_default();
            let has_options = manifest.as_ref().is_some_and(|manifest| {
                let raw = manifest.raw();
                raw.get("options_page").is_some()
                    || raw
                        .get("options_ui")
                        .and_then(|ui| ui.get("page"))
                        .is_some()
            });
            let (access, sites) = match &entry.access {
                Access::All => ("all", Vec::new()),
                Access::Click => ("click", Vec::new()),
                Access::Sites { sites } => ("sites", sites.clone()),
            };
            WebExtensionView {
                profile_id: profile.to_string(),
                install_id: entry.install,
                id: entry.id,
                name: entry.name,
                version: entry.version,
                description: entry.description,
                enabled: entry.enabled,
                icon: entry.icon,
                state: state.to_owned(),
                error,
                warnings,
                limitations,
                access: access.to_owned(),
                sites,
                site_scoped: !entry.hosts.is_empty(),
                has_options,
                held_update: entry.held_update,
                sideloaded: entry.sideloaded,
                pinned: entry.pinned,
                hidden: entry.hidden,
            }
        })
        .collect())
}

fn platform() -> Platform {
    if cfg!(target_os = "windows") {
        Platform::Windows
    } else {
        Platform::Macos
    }
}

fn extension_state(
    enabled: bool,
    status: Option<&WebExtensionStatus>,
    restore_finished: bool,
) -> (&'static str, Option<String>) {
    match (enabled, status) {
        (false, _) => ("off", None),
        (true, Some(WebExtensionStatus::Running(_))) => ("running", None),
        (true, Some(WebExtensionStatus::Failed(error))) => ("failed", Some(error.clone())),
        (true, None) if restore_finished => (
            "failed",
            Some("The browser could not start this extension. Retry to start it again.".into()),
        ),
        (true, _) => ("starting", None),
    }
}

enum RegistryMutation {
    Enabled { id: String, enabled: bool },
    Pinned { id: String, pinned: bool },
    Hidden { id: String, hidden: bool },
    Access { id: String, access: Access },
    Uninstall { id: String },
}

async fn publish_mutation(
    root: PathBuf,
    profile: ProfileId,
    mutation: RegistryMutation,
    active: impl Fn() -> bool + Send + 'static,
    dispatch: impl Fn(zephium_app::Command) -> bool + Send + 'static,
) -> Result<bool, String> {
    crate::webext::publication(move || execute_mutation(root, profile, mutation, active, dispatch))
        .await
}

fn execute_mutation(
    root: PathBuf,
    profile: ProfileId,
    mutation: RegistryMutation,
    active: impl Fn() -> bool,
    dispatch: impl Fn(zephium_app::Command) -> bool,
) -> Result<bool, String> {
    let extensions = WebExtensions {
        root,
        state: Default::default(),
    };
    let publication = PUBLICATION
        .lock()
        .map_err(|_| "Extension state is unavailable.")?;
    if !active() {
        return Err("The browser is unavailable.".into());
    }
    let mut registry = extensions.registry(profile);
    let id = match &mutation {
        RegistryMutation::Enabled { id, .. }
        | RegistryMutation::Pinned { id, .. }
        | RegistryMutation::Hidden { id, .. }
        | RegistryMutation::Access { id, .. }
        | RegistryMutation::Uninstall { id } => id,
    };
    let position = registry
        .extensions
        .iter()
        .position(|entry| &entry.id == id)
        .ok_or("That extension isn't installed.")?;
    // Set when the access was saved for a manager choice rather than applied.
    let mut held = false;
    let removed = match mutation {
        RegistryMutation::Enabled { enabled, .. } => {
            registry.extensions[position].enabled = enabled;
            None
        }
        RegistryMutation::Access { access, .. } => {
            // A manager the choice has replaced keeps its own access saved for
            // when the choice ends; the live access stays as the choice set it.
            let id = registry.extensions[position].id.clone();
            match registry.prefs.saved_access.get_mut(&id) {
                Some(saved) => {
                    *saved = access;
                    held = true;
                }
                None => registry.extensions[position].access = access,
            }
            None
        }
        RegistryMutation::Pinned { pinned, .. } => {
            // Where its button sits is the frame's business; the runtime
            // has nothing to reload.
            registry.extensions[position].pinned = pinned;
            return extensions.save_existing(profile, &registry).map(|()| false);
        }
        RegistryMutation::Hidden { hidden, .. } => {
            // Whether the icon shows in the sidebar is the frame's business;
            // the runtime has nothing to reload.
            registry.extensions[position].hidden = hidden;
            return extensions.save_existing(profile, &registry).map(|()| false);
        }
        RegistryMutation::Uninstall { .. } => {
            let removed = registry.extensions.remove(position);
            registry.prefs.forget(&removed.id);
            Some(removed)
        }
    };
    settle_choice(&mut registry);
    extensions.save_existing(profile, &registry)?;
    if let Some(entry) = removed {
        // Keep packages until the next launch: native may need to load one to erase its data.
        if let Some(install) = ExtensionInstallId::parse(&entry.install) {
            dispatch(zephium_app::Command::RemoveWebExtension {
                profile,
                extension: Box::new(extensions.load(&entry, install, false)),
            });
        }
    }
    drop(publication);
    extensions.apply_with(profile, &mut registry, active, dispatch);
    Ok(held)
}

async fn mutate_profile(
    shell: &Handle,
    extensions: &WebExtensions,
    profile: ProfileId,
    mutation: RegistryMutation,
) -> Result<(), String> {
    mutate_profile_held(shell, extensions, profile, mutation)
        .await
        .map(|_| ())
}

/// Like `mutate_profile`, and reports whether a manager choice held the change.
async fn mutate_profile_held(
    shell: &Handle,
    extensions: &WebExtensions,
    profile: ProfileId,
    mutation: RegistryMutation,
) -> Result<bool, String> {
    let active = shell.callback_handle();
    let dispatch = active.clone();
    publish_mutation(
        extensions.root.clone(),
        profile,
        mutation,
        move || active.is_accepting_commands(),
        move |command| dispatch.dispatch(command),
    )
    .await
}

pub(in crate::webext) async fn set_enabled(
    shell: &Handle,
    extensions: &WebExtensions,
    id: &str,
    enabled: bool,
) -> Result<(), String> {
    let profile = target(shell, None).await?.profile;
    mutate_profile(
        shell,
        extensions,
        profile,
        RegistryMutation::Enabled {
            id: id.to_owned(),
            enabled,
        },
    )
    .await
}

pub(in crate::webext) async fn set_pinned(
    shell: &Handle,
    extensions: &WebExtensions,
    id: &str,
    pinned: bool,
) -> Result<(), String> {
    let profile = target(shell, None).await?.profile;
    mutate_profile(
        shell,
        extensions,
        profile,
        RegistryMutation::Pinned {
            id: id.to_owned(),
            pinned,
        },
    )
    .await
}

pub(in crate::webext) async fn set_hidden(
    shell: &Handle,
    extensions: &WebExtensions,
    id: &str,
    hidden: bool,
) -> Result<(), String> {
    let profile = target(shell, None).await?.profile;
    mutate_profile(
        shell,
        extensions,
        profile,
        RegistryMutation::Hidden {
            id: id.to_owned(),
            hidden,
        },
    )
    .await
}

/// Choosing a manager per site works on Windows only; every other host answers
/// the unavailable reply before anything is read or written.
fn choice_gate() -> Result<(), String> {
    if cfg!(target_os = "windows") {
        Ok(())
    } else {
        Err(super::UNAVAILABLE.into())
    }
}

/// Most managers and sites one choice may name.
const MAX_CHOICE_MANAGERS: usize = 16;
const MAX_CHOICE_SITES: usize = 64;

/// Checks a choice from the frame against the installed extensions and returns
/// what the registry stores. Saved access is carried over unchanged.
fn checked_choice(
    choice: &ManagerChoice,
    installed: &[Entry],
    current: &ManagerPrefs,
) -> Result<ManagerPrefs, String> {
    if choice.managers.len() > MAX_CHOICE_MANAGERS || choice.sites.len() > MAX_CHOICE_SITES {
        return Err("Invalid request.".into());
    }
    let mut managers = choice.managers.clone();
    managers.sort();
    managers.dedup();
    for id in &managers {
        if !installed.iter().any(|entry| &entry.id == id) {
            return Err("That extension isn't installed.".into());
        }
    }
    if choice
        .default
        .as_ref()
        .is_some_and(|default| !managers.contains(default))
    {
        return Err("Invalid request.".into());
    }
    let mut sites = BTreeMap::new();
    for (site, manager) in &choice.sites {
        let host = checked_site(site)?;
        if !managers.contains(manager) || sites.insert(host, manager.clone()).is_some() {
            return Err("Invalid request.".into());
        }
    }
    Ok(ManagerPrefs {
        managers,
        default: choice.default.clone(),
        sites,
        saved_access: current.saved_access.clone(),
    })
}

/// A website as the person typed it, reduced to its host. A wildcard, or a
/// name without a dot such as a bare top-level domain, is refused: it would
/// grant the manager every site under it.
fn checked_site(site: &str) -> Result<String, String> {
    if site.contains('*') {
        return Err("Invalid request.".into());
    }
    let host = site_host(site).ok_or("Invalid request.")?;
    if !host.contains('.') {
        return Err("Invalid request.".into());
    }
    Ok(host)
}

impl ManagerPrefs {
    /// Drops what the choice holds for an extension that was removed.
    fn forget(&mut self, id: &str) {
        self.managers.retain(|manager| manager != id);
        if self.default.as_deref() == Some(id) {
            self.default = None;
        }
        self.sites.retain(|_, owner| owner.as_str() != id);
        self.saved_access.remove(id);
    }
}

/// One manager's access as the choice plans it.
#[derive(Debug, PartialEq, Eq)]
struct ManagerPlan {
    access: Access,
    /// The access to keep for when the choice ends, or `None` when nothing needs keeping.
    saved_access: Option<Access>,
}

/// Plans a manager's access under the choice. The base is the access the person
/// set, which is the saved one while the choice holds it, otherwise `live`. A
/// site entry naming one manager takes that site off every other manager that is
/// limited to a list of sites. A manager with access to every site keeps it, and
/// a default on its own changes no access (docs/fork-password-managers.md).
/// `None` for a manager the choice does not name.
fn plan_for(prefs: &ManagerPrefs, id: &str, live: &Access) -> Option<ManagerPlan> {
    if !prefs.managers.iter().any(|manager| manager == id) {
        return None;
    }
    let base = prefs
        .saved_access
        .get(id)
        .cloned()
        .unwrap_or_else(|| live.clone());
    let access = match &base {
        Access::Sites { sites } => {
            let mut kept: Vec<String> = sites
                .iter()
                .filter(|site| prefs.sites.get(*site).is_none_or(|owner| owner == id))
                .cloned()
                .collect();
            kept.sort();
            kept.dedup();
            Access::Sites { sites: kept }
        }
        other => other.clone(),
    };
    Some(if access == base {
        ManagerPlan {
            access: base,
            saved_access: None,
        }
    } else {
        ManagerPlan {
            access,
            saved_access: Some(base),
        }
    })
}

/// Brings every manager's access in line with the choice. A manager the choice
/// no longer names gets back the access it saved; a named one gets its plan.
/// The caller re-prepares the packages afterwards.
fn settle_choice(registry: &mut Registry) {
    let stale: Vec<String> = registry
        .prefs
        .saved_access
        .keys()
        .filter(|id| !registry.prefs.managers.contains(*id))
        .cloned()
        .collect();
    for id in stale {
        let Some(saved) = registry.prefs.saved_access.remove(&id) else {
            continue;
        };
        if let Some(entry) = registry.extensions.iter_mut().find(|entry| entry.id == id) {
            entry.access = saved;
        }
    }
    let managers = registry.prefs.managers.clone();
    for id in managers {
        let Some(entry) = registry.extensions.iter_mut().find(|entry| entry.id == id) else {
            continue;
        };
        let Some(plan) = plan_for(&registry.prefs, &id, &entry.access) else {
            continue;
        };
        entry.access = plan.access;
        match plan.saved_access {
            Some(saved) => {
                registry.prefs.saved_access.insert(id, saved);
            }
            None => {
                registry.prefs.saved_access.remove(&id);
            }
        }
    }
}

/// Writes a checked choice into the profile registry, settles every manager's
/// access under it and re-prepares the packages.
fn execute_choice(
    root: PathBuf,
    profile: ProfileId,
    choice: ManagerChoice,
    active: impl Fn() -> bool,
    dispatch: impl FnOnce(zephium_app::Command) -> bool,
) -> Result<(), String> {
    let extensions = WebExtensions {
        root,
        state: Default::default(),
    };
    let publication = PUBLICATION
        .lock()
        .map_err(|_| "Extension state is unavailable.")?;
    if !active() {
        return Err("The browser is unavailable.".into());
    }
    let mut registry = extensions.registry(profile);
    registry.prefs = checked_choice(&choice, &registry.extensions, &registry.prefs)?;
    settle_choice(&mut registry);
    extensions.save_existing(profile, &registry)?;
    drop(publication);
    extensions.apply_with(profile, &mut registry, active, dispatch);
    Ok(())
}

/// Saves which manager acts on which site.
pub(in crate::webext) async fn set_manager_prefs(
    shell: &Handle,
    extensions: &WebExtensions,
    choice: ManagerChoice,
) -> Result<(), String> {
    choice_gate()?;
    let profile = target(shell, None).await?.profile;
    let active = shell.callback_handle();
    let dispatch = active.clone();
    let root = extensions.root.clone();
    crate::webext::publication(move || {
        execute_choice(
            root,
            profile,
            choice,
            move || active.is_accepting_commands(),
            move |command| dispatch.dispatch(command),
        )
    })
    .await
}

/// Reads the saved choice for the interface. The registry lock keeps a save in
/// progress from being read half-written. A missing registry holds no choice;
/// one that cannot be read is refused, so the interface never loads an empty
/// choice over a saved one.
fn read_saved_choice(
    extensions: &WebExtensions,
    profile: ProfileId,
) -> Result<ManagerChoice, String> {
    let _registry_io = zephium_core::extensions::REGISTRY_IO
        .lock()
        .map_err(|_| "Extension state is unavailable.")?;
    let bytes = match std::fs::read(extensions.registry_path(profile)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ManagerChoice::default())
        }
        Err(_) => return Err("Extension state is unavailable.".into()),
    };
    let registry: Registry =
        serde_json::from_slice(&bytes).map_err(|_| "Extension state is unavailable.")?;
    Ok(ManagerChoice {
        managers: registry.prefs.managers,
        default: registry.prefs.default,
        sites: registry.prefs.sites,
    })
}

pub(in crate::webext) async fn manager_prefs(
    shell: &Handle,
    extensions: &WebExtensions,
) -> Result<ManagerChoice, String> {
    choice_gate()?;
    let profile = target(shell, None).await?.profile;
    read_saved_choice(extensions, profile)
}

pub(in crate::webext) async fn retry(
    shell: &Handle,
    extensions: &WebExtensions,
    profile: ProfileId,
    install: ExtensionInstallId,
) -> Result<(), String> {
    RETRYING
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Acquire,
        )
        .map_err(|_| "Another extension retry is still running. Try again shortly.")?;
    let retrying = Retrying;
    if target(shell, None).await?.profile != profile {
        return Err("The extension profile changed. Open Extensions again.".into());
    }
    let root = extensions.root.clone();
    let callback = shell.callback_handle();
    crate::webext::publication(move || {
        let _retrying = retrying;
        if !callback.is_accepting_commands() {
            return Err("The browser is unavailable.".into());
        }
        let extensions = WebExtensions {
            root,
            state: Default::default(),
        };
        let mut registry = Registry::default();
        let prepared = extensions
            .prepare_profile(profile, &mut registry, Some(install))
            .ok_or("The installed extension changed. Open Extensions again.")?;
        if !extensions.commit_prepared(
            profile,
            &registry,
            prepared,
            || callback.is_accepting_commands(),
            |command| callback.dispatch(command),
        ) {
            return Err("The installed extension changed. Open Extensions again.".into());
        }
        Ok(())
    })
    .await
}

pub(in crate::webext) async fn set_access(
    shell: &Handle,
    extensions: &WebExtensions,
    id: &str,
    mode: &str,
    sites: Vec<String>,
) -> Result<AccessResult, String> {
    let access = match mode {
        "all" => Access::All,
        "click" if !cfg!(target_os = "windows") => Access::Click,
        "sites" => {
            let mut sites: Vec<String> = sites.iter().filter_map(|site| site_host(site)).collect();
            sites.sort();
            sites.dedup();
            Access::Sites { sites }
        }
        _ => return Err("Unknown site access.".into()),
    };
    let profile = target(shell, None).await?.profile;
    let saved_for_choice = mutate_profile_held(
        shell,
        extensions,
        profile,
        RegistryMutation::Access {
            id: id.to_owned(),
            access,
        },
    )
    .await?;
    Ok(AccessResult { saved_for_choice })
}

pub(in crate::webext) async fn open_options(shell: &Handle, id: &str) -> Result<(), String> {
    let profile = target(shell, None).await?.profile;
    shell.dispatch(zephium_app::Command::OpenWebExtensionOptions {
        profile,
        extension_id: id.to_owned(),
    });
    Ok(())
}

pub(in crate::webext) fn answer_access(
    dispatch: impl FnOnce(zephium_app::Command),
    extensions: &WebExtensions,
    request: zephium_ipc::WebExtensionAccessRequestView,
    allowed: bool,
) -> Result<(), String> {
    let profile = ProfileId::parse(&request.profile_id).ok_or("Invalid profile.")?;
    let number: u64 = request.request.parse().map_err(|_| "Invalid request.")?;
    if allowed {
        let _publication = PUBLICATION
            .lock()
            .map_err(|_| "Extension state is unavailable.")?;
        let mut registry = extensions.registry(profile);
        if let Some(entry) = registry
            .extensions
            .iter_mut()
            .find(|entry| entry.id == request.extension_id)
        {
            if request.permissions.iter().any(|p| p == "nativeMessaging") {
                entry.native_messaging_granted = entry.publisher_verified;
            }
            for permission in request.permissions {
                if !entry.permissions.contains(&permission) {
                    entry.permissions.push(permission);
                }
            }
            for pattern in request.patterns {
                if !entry.hosts.contains(&pattern) {
                    entry.hosts.push(pattern);
                }
            }
            if let Err(error) = extensions.save_existing(profile, &registry) {
                dispatch(zephium_app::Command::AnswerWebExtensionAccess {
                    profile,
                    request: number,
                    allowed: false,
                });
                return Err(error);
            }
        }
    }
    dispatch(zephium_app::Command::AnswerWebExtensionAccess {
        profile,
        request: number,
        allowed,
    });
    Ok(())
}

pub(in crate::webext) fn access_removed(
    extensions: &WebExtensions,
    removal: zephium_ipc::WebExtensionAccessRemovalView,
) -> Result<(), String> {
    let profile = ProfileId::parse(&removal.profile_id).ok_or("Invalid profile.")?;
    let _publication = PUBLICATION
        .lock()
        .map_err(|_| "Extension state is unavailable.")?;
    let mut registry = extensions.registry(profile);
    let Some(entry) = registry
        .extensions
        .iter_mut()
        .find(|entry| entry.id == removal.extension_id)
    else {
        return Ok(());
    };
    // Access the person accepted at install stays; only what was granted
    // later can be given up.
    let native = entry.native_messaging_granted
        && removal.permissions.iter().any(|p| p == "nativeMessaging");
    entry.native_messaging_granted &= !native;
    let reviewed = |permission: &String| {
        entry.reviewed_permissions.contains(permission) || permission == "nativeMessaging"
    };
    let before = (entry.permissions.len(), entry.hosts.len());
    entry
        .permissions
        .retain(|permission| reviewed(permission) || !removal.permissions.contains(permission));
    entry.hosts.retain(|host| !removal.patterns.contains(host));
    if !native && before == (entry.permissions.len(), entry.hosts.len()) {
        return Ok(());
    }
    extensions.save_existing(profile, &registry)
}

pub(in crate::webext) async fn uninstall(
    shell: &Handle,
    extensions: &WebExtensions,
    id: &str,
) -> Result<(), String> {
    let profile = target(shell, None).await?.profile;
    mutate_profile(
        shell,
        extensions,
        profile,
        RegistryMutation::Uninstall { id: id.to_owned() },
    )
    .await
}

#[cfg(test)]
#[test]
fn hardening_rejected_startup_delivery_settles_as_failed_instead_of_starting_forever() {
    assert_eq!(extension_state(true, None, false).0, "starting");
    let (state, error) = extension_state(true, None, true);
    assert_eq!(state, "failed");
    assert!(error.unwrap().contains("Retry"));
    assert_eq!(
        extension_state(true, Some(&WebExtensionStatus::Loading), true).0,
        "starting"
    );
    assert_eq!(extension_state(false, None, true), ("off", None));
}

#[cfg(test)]
#[tokio::test(flavor = "current_thread")]
async fn registry_mutations_leave_the_async_executor_responsive() {
    for mutation in [
        RegistryMutation::Enabled {
            id: "missing".into(),
            enabled: false,
        },
        RegistryMutation::Access {
            id: "missing".into(),
            access: Access::Click,
        },
        RegistryMutation::Uninstall {
            id: "missing".into(),
        },
    ] {
        let (ready, held) = std::sync::mpsc::channel();
        let (progress, observed) = std::sync::mpsc::channel();
        let supervisor = std::thread::spawn(move || {
            let lock = PUBLICATION.lock().unwrap();
            ready.send(()).unwrap();
            let responsive = observed.recv_timeout(Duration::from_secs(2)).is_ok();
            drop(lock);
            responsive
        });
        held.recv_timeout(Duration::from_secs(3)).unwrap();
        let root = tempfile::tempdir().unwrap();
        let path = root.path().to_owned();
        let (entered, started) = tokio::sync::oneshot::channel();
        let operation = tokio::spawn(async move {
            entered.send(()).unwrap();
            publish_mutation(path, ProfileId::generate(), mutation, || true, |_| true).await
        });
        started.await.unwrap();
        let _ = progress.send(());
        assert!(operation.await.unwrap().is_err());
        assert!(
            supervisor.join().unwrap(),
            "a profile mutation blocked the async executor on PUBLICATION"
        );
    }
}
