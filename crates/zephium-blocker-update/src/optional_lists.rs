//! Bounded runtime fetch and cache for user-selected optional blocker lists.
//!
//! Optional lists are never bundled into the installer. Each enabled list is
//! fetched directly from its fixed publisher HTTPS URL via
//! [`OfficialFilterClient`] and persisted under `<root>/optional/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use zephium_blocker::{PolicySource, SourceFormat, SourceId};
use zephium_update_transport::official_filters::{
    FilterResponse, FilterValidators, OfficialFilterClient, OptionalFilter,
};

/// Maximum accepted UTF-8 byte size for any single optional list (8 MiB).
pub const MAX_OPTIONAL_LIST_BYTES: usize = 8 * 1024 * 1024;
/// Default refresh interval for cached optional lists (24 hours).
const REFRESH_INTERVAL_SECS: u64 = 24 * 60 * 60;

/// User selection of optional blocker lists.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OptionalListSelection {
    /// Fanboy's Annoyance List (`blocker.list.annoyances`).
    pub annoyances: bool,
    /// EasyList Cookie List (`blocker.list.cookies`).
    pub cookies: bool,
    /// Fanboy's Social Blocking List (`blocker.list.social`).
    pub social: bool,
    /// Online Malicious URL Blocklist (`blocker.list.malware`).
    pub malware: bool,
    /// AdGuard Tracking Protection (`blocker.list.adguard_extra`).
    pub adguard_extra: bool,
    /// uBlock Origin extra annoyances (`blocker.list.ublock_extra`).
    pub ublock_extra: bool,
}

impl OptionalListSelection {
    /// Builds a selection from a boolean preference lookup closure.
    pub fn from_preferences(mut get: impl FnMut(&str) -> bool) -> Self {
        Self {
            annoyances: get(OptionalFilter::Annoyances.preference_key()),
            cookies: get(OptionalFilter::Cookies.preference_key()),
            social: get(OptionalFilter::Social.preference_key()),
            malware: get(OptionalFilter::Malware.preference_key()),
            adguard_extra: get(OptionalFilter::AdguardExtra.preference_key()),
            ublock_extra: get(OptionalFilter::UblockExtra.preference_key()),
        }
    }

    /// Returns whether `filter` is enabled in this selection.
    pub const fn is_enabled(self, filter: OptionalFilter) -> bool {
        match filter {
            OptionalFilter::Annoyances => self.annoyances,
            OptionalFilter::Cookies => self.cookies,
            OptionalFilter::Social => self.social,
            OptionalFilter::Malware => self.malware,
            OptionalFilter::AdguardExtra => self.adguard_extra,
            OptionalFilter::UblockExtra => self.ublock_extra,
        }
    }

    /// Returns enabled optional filters in deterministic catalog order.
    pub fn enabled_filters(self) -> Vec<OptionalFilter> {
        OptionalFilter::ALL
            .into_iter()
            .filter(|filter| self.is_enabled(*filter))
            .collect()
    }

    /// Returns `true` when no optional lists are enabled.
    pub const fn is_empty(self) -> bool {
        !(self.annoyances
            || self.cookies
            || self.social
            || self.malware
            || self.adguard_extra
            || self.ublock_extra)
    }
}

/// The malware list names one host or address per line; as a plain filter such
/// a line would match anywhere in an address. Each becomes a rule for exactly
/// that host (fork, T-1235). Anything else in the file is dropped.
fn host_rules(text: &str) -> String {
    let mut rules = String::with_capacity(text.len() + text.len() / 8);
    for host in text.lines().map(str::trim) {
        let plain = !host.is_empty()
            && host.contains('.')
            && host
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'));
        if plain {
            rules.push_str("||");
            rules.push_str(host);
            rules.push_str("^\n");
        }
    }
    rules
}

/// Starts the heading of every part the annoyances list is put together from.
const PART_HEADING: &str = "! *** ";
/// Starts the heading of a part that comes from the cookie list.
const COOKIE_PART_HEADING: &str = "! *** easylist:easylist_cookie/";

/// The annoyances list also carries the cookie list, which hides banners
/// before they can be refused (fork, T-1567). Returns the text without those
/// parts, or `None` when it has no such part.
fn without_cookie_parts(text: &str) -> Option<String> {
    let mut kept = String::with_capacity(text.len());
    let mut in_cookie_part = false;
    let mut found = false;
    for line in text.split_inclusive('\n') {
        if line.starts_with(PART_HEADING) {
            in_cookie_part = line.starts_with(COOKIE_PART_HEADING);
            found |= in_cookie_part;
        }
        if !in_cookie_part {
            kept.push_str(line);
        }
    }
    found.then_some(kept)
}

static DIAGNOSTICS: OnceLock<fn(std::fmt::Arguments<'_>)> = OnceLock::new();

/// Summary of one bounded optional-list refresh pass.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OptionalRefreshReport {
    /// Lists downloaded and persisted with new content.
    pub updated: usize,
    /// Lists still fresh or confirmed unchanged via HTTP 304.
    pub unchanged: usize,
    /// Lists that failed to fetch or validate (previous cache kept if valid).
    pub failed: usize,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct CachedMeta {
    etag: Option<String>,
    last_modified: Option<String>,
    fetched_unix: u64,
}

/// Disk-backed cache for runtime-fetched optional filter lists.
#[derive(Clone, Debug)]
pub struct OptionalListCache {
    dir: PathBuf,
}

impl OptionalListCache {
    /// Opens (without eagerly creating) the optional-list cache directory under `storage_root`.
    pub fn new(storage_root: impl AsRef<Path>) -> Self {
        Self {
            dir: storage_root
                .as_ref()
                .join(crate::official_store::OPTIONAL_DIRECTORY),
        }
    }

    /// Where the cache writes its log lines, never an address (fork, T-1567).
    /// The first sink stays.
    pub fn set_diagnostics(sink: fn(std::fmt::Arguments<'_>)) {
        let _ = DIAGNOSTICS.set(sink);
    }

    /// Loads validated cached [`PolicySource`]s for every enabled optional list.
    ///
    /// The annoyances list comes without its cookie parts unless the cookie
    /// list itself is selected; the stored file stays as downloaded.
    ///
    /// Missing, oversized, or non-UTF-8 files are safely skipped without failing
    /// the core built-in catalog.
    pub fn load_cached_sources(&self, selection: OptionalListSelection) -> Vec<PolicySource> {
        let mut out = Vec::new();
        for filter in selection.enabled_filters() {
            if let (Ok(id), Some(text)) = (SourceId::new(filter.id()), self.read_validated(filter))
            {
                let text = match filter {
                    OptionalFilter::Malware => host_rules(&text),
                    OptionalFilter::Annoyances if !selection.cookies => without_cookie_parts(&text)
                        .unwrap_or_else(|| {
                            if let Some(sink) = DIAGNOSTICS.get() {
                                sink(format_args!(
                                    "blocker: annoyances list has no cookie parts, used unchanged"
                                ));
                            }
                            text
                        }),
                    _ => text,
                };
                out.push(PolicySource::new(id, SourceFormat::Standard, text.into()));
            }
        }
        out
    }

    /// Persists one validated optional filter payload atomically on disk.
    pub fn store_bytes(
        &self,
        filter: OptionalFilter,
        bytes: &[u8],
        validators: &FilterValidators,
        now_unix: u64,
    ) -> std::io::Result<()> {
        if bytes.is_empty() || bytes.len() > MAX_OPTIONAL_LIST_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "optional filter size out of bounds",
            ));
        }
        if std::str::from_utf8(bytes).is_err() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "optional filter is not valid UTF-8",
            ));
        }
        fs::create_dir_all(&self.dir)?;
        write_atomic(&self.list_path(filter), bytes)?;
        let meta = CachedMeta {
            etag: validators.etag.clone(),
            last_modified: validators.last_modified.clone(),
            fetched_unix: now_unix,
        };
        let meta_bytes = serde_json::to_vec(&meta).map_err(std::io::Error::other)?;
        write_atomic(&self.meta_path(filter), &meta_bytes)?;
        Ok(())
    }

    /// Refreshes all enabled optional lists that are missing or stale over HTTPS.
    pub async fn refresh_enabled(
        &self,
        client: &OfficialFilterClient,
        selection: OptionalListSelection,
        force: bool,
    ) -> OptionalRefreshReport {
        let now_unix = unix_now();
        let mut report = OptionalRefreshReport::default();
        for filter in selection.enabled_filters() {
            let meta = self.read_meta(filter);
            let has_valid_body = self.read_validated(filter).is_some();
            if !force
                && has_valid_body
                && meta.as_ref().is_some_and(|m| {
                    now_unix.saturating_sub(m.fetched_unix) < REFRESH_INTERVAL_SECS
                })
            {
                report.unchanged += 1;
                continue;
            }
            let validators = meta.as_ref().map(|m| FilterValidators {
                etag: m.etag.clone(),
                last_modified: m.last_modified.clone(),
            });
            match client.fetch_optional(filter, validators.as_ref()).await {
                Ok(FilterResponse::NotModified) if has_valid_body => {
                    if let Some(mut m) = meta {
                        m.fetched_unix = now_unix;
                        if let Ok(bytes) = serde_json::to_vec(&m) {
                            let _ = write_atomic(&self.meta_path(filter), &bytes);
                        }
                    }
                    report.unchanged += 1;
                }
                Ok(FilterResponse::Modified { bytes, validators })
                    if self
                        .store_bytes(filter, &bytes, &validators, now_unix)
                        .is_ok() =>
                {
                    report.updated += 1;
                }
                _ => {
                    report.failed += 1;
                }
            }
        }
        report
    }

    /// Synchronous bounded refresh helper for non-async callers (creates a
    /// current-thread Tokio runtime, fetches stale/missing enabled lists over
    /// HTTPS, and shuts down immediately).
    pub fn refresh_enabled_blocking(
        &self,
        selection: OptionalListSelection,
        force: bool,
    ) -> OptionalRefreshReport {
        if selection.is_empty() {
            return OptionalRefreshReport::default();
        }
        let Ok(client) = OfficialFilterClient::new() else {
            return OptionalRefreshReport {
                failed: selection.enabled_filters().len(),
                ..Default::default()
            };
        };
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return OptionalRefreshReport {
                failed: selection.enabled_filters().len(),
                ..Default::default()
            };
        };
        rt.block_on(self.refresh_enabled(&client, selection, force))
    }

    fn list_path(&self, filter: OptionalFilter) -> PathBuf {
        self.dir.join(format!("{}.txt", filter.id()))
    }

    fn meta_path(&self, filter: OptionalFilter) -> PathBuf {
        self.dir.join(format!("{}.meta.json", filter.id()))
    }

    fn read_meta(&self, filter: OptionalFilter) -> Option<CachedMeta> {
        let bytes = fs::read(self.meta_path(filter)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn read_validated(&self, filter: OptionalFilter) -> Option<String> {
        let path = self.list_path(filter);
        let meta = fs::metadata(&path).ok()?;
        if meta.len() == 0 || meta.len() > MAX_OPTIONAL_LIST_BYTES as u64 {
            return None;
        }
        let bytes = fs::read(&path).ok()?;
        if bytes.is_empty() || bytes.len() > MAX_OPTIONAL_LIST_BYTES {
            return None;
        }
        String::from_utf8(bytes).ok()
    }
}

fn write_atomic(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = target.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, target)?;
    Ok(())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_malware_host_becomes_a_rule_for_exactly_that_host() {
        assert_eq!(
            host_rules(
                "# Title: x.y\nbad.example\n 1.55.243.196 \nlocalhost\nbad.example/path\n||a.b^\n"
            ),
            "||bad.example^\n||1.55.243.196^\n"
        );
    }

    const MIXED: &str = "! Title: t\n\
        ! *** easylist:fanboy-addon/a.txt ***\n||a.example^\n\
        ! *** easylist:easylist_cookie/b.txt ***\n! note\n##.cookie-b\n\
        ! *** easylist:easylist_cookie/c.txt ***\n##.cookie-c\n\
        ! *** easylist:fanboy-addon/d.txt ***\n##.d\n\
        ! *** easylist:easylist_cookie/e.txt ***\n##.cookie-e";
    const WITHOUT_COOKIES: &str = "! Title: t\n\
        ! *** easylist:fanboy-addon/a.txt ***\n||a.example^\n\
        ! *** easylist:fanboy-addon/d.txt ***\n##.d\n";

    #[test]
    fn cookie_parts_end_at_the_next_heading() {
        assert_eq!(
            without_cookie_parts(MIXED).as_deref(),
            Some(WITHOUT_COOKIES)
        );
        assert_eq!(without_cookie_parts(WITHOUT_COOKIES), None);
        assert_eq!(without_cookie_parts("||a.example^\n"), None);
    }

    #[test]
    fn annoyances_keep_their_cookie_parts_only_for_only_hide() {
        let dir = tempfile::tempdir().unwrap();
        let cache = OptionalListCache::new(dir.path());
        let loaded_len = |stored: &str, banners: Option<&str>| {
            cache
                .store_bytes(
                    OptionalFilter::Annoyances,
                    stored.as_bytes(),
                    &FilterValidators::default(),
                    1,
                )
                .unwrap();
            let selection = OptionalListSelection::from_preferences(|key| match key {
                "blocker.list.annoyances" => true,
                "blocker.list.cookies" => zephium_core::preferences::cookie_list_on(banners),
                _ => false,
            });
            let loaded = cache.load_cached_sources(selection);
            assert_eq!(loaded.len(), 1);
            assert_eq!(
                cache.read_validated(OptionalFilter::Annoyances).as_deref(),
                Some(stored),
                "the stored file stays as downloaded"
            );
            loaded[0].byte_len()
        };
        for banners in [None, Some("refuse"), Some("off")] {
            assert_eq!(
                loaded_len(MIXED, banners),
                WITHOUT_COOKIES.len(),
                "{banners:?}"
            );
            assert_eq!(
                loaded_len("||a.example^\n", banners),
                "||a.example^\n".len(),
                "{banners:?}"
            );
        }
        assert_eq!(loaded_len(MIXED, Some("hide")), MIXED.len());
    }

    #[test]
    fn selection_maps_preferences_and_loads_only_enabled_cached_lists() {
        let dir = tempfile::tempdir().unwrap();
        let cache = OptionalListCache::new(dir.path());
        let validators = FilterValidators {
            etag: Some("\"v1\"".into()),
            last_modified: None,
        };
        cache
            .store_bytes(
                OptionalFilter::Annoyances,
                b"||annoyance.example^\n",
                &validators,
                1_700_000_000,
            )
            .unwrap();
        cache
            .store_bytes(
                OptionalFilter::Social,
                b"||social.example^\n",
                &validators,
                1_700_000_000,
            )
            .unwrap();

        let sel = OptionalListSelection::from_preferences(|key| key == "blocker.list.annoyances");
        assert!(!sel.is_empty());
        assert_eq!(sel.enabled_filters(), vec![OptionalFilter::Annoyances]);

        let loaded = cache.load_cached_sources(sel);
        assert_eq!(loaded.len(), 1);
        assert!(loaded[0].byte_len() > 0);
    }

    #[test]
    fn store_rejects_empty_and_invalid_utf8_payloads() {
        let dir = tempfile::tempdir().unwrap();
        let cache = OptionalListCache::new(dir.path());
        let validators = FilterValidators::default();
        assert!(cache
            .store_bytes(OptionalFilter::Cookies, b"", &validators, 1)
            .is_err());
        assert!(cache
            .store_bytes(OptionalFilter::Cookies, &[0xff, 0xfe], &validators, 1)
            .is_err());
    }
}
