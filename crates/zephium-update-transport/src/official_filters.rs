//! Bounded requests to the official filter list publisher endpoints.
//!
//! HTTPS authenticates the server and transport. It does not provide a
//! publisher signature or signed freshness. Callers validate and stage sources
//! before native compilation and durable activation.

use futures_util::TryStreamExt;
use reqwest::header::{
    ACCEPT, ACCEPT_ENCODING, CONTENT_ENCODING, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH,
    LAST_MODIFIED, RETRY_AFTER,
};
use reqwest::{Client, StatusCode};
use std::time::Duration;

/// The entire allowlist of remotely maintained subscription sources.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OfficialFilter {
    /// Advertising filters published by EasyList.
    EasyList,
    /// Tracking filters published by EasyList.
    EasyPrivacy,
    /// uBlock Origin's own filters.
    UblockFilters,
    /// uBlock Origin's quick fixes, updated several times a day.
    UblockQuickFixes,
    /// uBlock Origin's filters for link shorteners.
    UblockLinkShorteners,
    /// uBlock Origin's privacy filters.
    UblockPrivacy,
    /// uBlock Origin's filters against CPU and bandwidth abuse.
    UblockResourceAbuse,
    /// uBlock Origin's exceptions for pages the other lists break.
    UblockUnbreak,
    /// uBlock Origin's list of scam and malware sites.
    UblockBadware,
}
impl OfficialFilter {
    /// Every source, in catalog order.
    pub const ALL: [Self; 9] = [
        Self::EasyList,
        Self::EasyPrivacy,
        Self::UblockFilters,
        Self::UblockQuickFixes,
        Self::UblockLinkShorteners,
        Self::UblockPrivacy,
        Self::UblockResourceAbuse,
        Self::UblockUnbreak,
        Self::UblockBadware,
    ];

    /// Fixed canonical HTTPS URL. No caller-controlled URL is accepted.
    pub const fn url(self) -> &'static str {
        match self {
            Self::EasyList => "https://easylist.to/easylist/easylist.txt",
            Self::EasyPrivacy => "https://easylist.to/easylist/easyprivacy.txt",
            // uBlock Origin's own build of filters.txt with its includes:
            // the general filters and one file per year.
            Self::UblockFilters => "https://ublockorigin.github.io/uAssets/filters/filters.min.txt",
            Self::UblockQuickFixes => {
                "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt"
            }
            Self::UblockLinkShorteners => {
                "https://ublockorigin.github.io/uAssets/filters/ubo-link-shorteners.txt"
            }
            Self::UblockPrivacy => "https://ublockorigin.github.io/uAssets/filters/privacy.min.txt",
            Self::UblockResourceAbuse => {
                "https://ublockorigin.github.io/uAssets/filters/resource-abuse.txt"
            }
            Self::UblockUnbreak => "https://ublockorigin.github.io/uAssets/filters/unbreak.min.txt",
            Self::UblockBadware => "https://ublockorigin.github.io/uAssets/filters/badware.min.txt",
        }
    }

    /// Stable source identifier, as compiled.
    pub const fn id(self) -> &'static str {
        match self {
            Self::EasyList => "easylist",
            Self::EasyPrivacy => "easyprivacy",
            Self::UblockFilters => "ublock-filters",
            Self::UblockQuickFixes => "ublock-quick-fixes",
            Self::UblockLinkShorteners => "ublock-link-shorteners",
            Self::UblockPrivacy => "ublock-privacy",
            Self::UblockResourceAbuse => "ublock-resource-abuse",
            Self::UblockUnbreak => "ublock-unbreak",
            Self::UblockBadware => "ublock-badware",
        }
    }
}

/// User-selected optional filter lists fetched at runtime over HTTPS.
///
/// None of these lists are bundled into the application installer.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum OptionalFilter {
    /// Fanboy's Annoyance List.
    Annoyances,
    /// EasyList Cookie List.
    Cookies,
    /// Fanboy's Social Blocking List.
    Social,
    /// Online Malicious URL Blocklist (URLHaus).
    Malware,
    /// AdGuard Tracking Protection filter list.
    AdguardExtra,
    /// uBlock Origin extra annoyances filter list.
    UblockExtra,
}

impl OptionalFilter {
    /// Every optional source, in deterministic catalog order.
    pub const ALL: [Self; 6] = [
        Self::Annoyances,
        Self::Cookies,
        Self::Social,
        Self::Malware,
        Self::AdguardExtra,
        Self::UblockExtra,
    ];

    /// Fixed canonical HTTPS URL. No caller-controlled URL is accepted.
    pub const fn url(self) -> &'static str {
        match self {
            Self::Annoyances => "https://easylist.to/easylist/fanboy-annoyance.txt",
            Self::Cookies => {
                "https://ublockorigin.github.io/uAssets/thirdparties/easylist-cookies.txt"
            }
            Self::Social => "https://easylist.to/easylist/fanboy-social.txt",
            Self::Malware => {
                "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-domains-online.txt"
            }
            // The tracking servers of AdGuard's filter; its full file holds
            // 550,000 rules, more than all other lists together.
            Self::AdguardExtra => {
                "https://raw.githubusercontent.com/AdguardTeam/AdguardFilters/master/SpywareFilter/sections/tracking_servers.txt"
            }
            Self::UblockExtra => {
                "https://ublockorigin.github.io/uAssets/filters/annoyances-others.txt"
            }
        }
    }

    /// Stable source identifier, as compiled.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Annoyances => "optional-annoyances",
            Self::Cookies => "optional-cookies",
            Self::Social => "optional-social",
            Self::Malware => "optional-malware",
            Self::AdguardExtra => "optional-adguard-extra",
            Self::UblockExtra => "optional-ublock-extra",
        }
    }

    /// Corresponding persisted boolean preference key.
    pub const fn preference_key(self) -> &'static str {
        match self {
            Self::Annoyances => "blocker.list.annoyances",
            Self::Cookies => "blocker.list.cookies",
            Self::Social => "blocker.list.social",
            Self::Malware => "blocker.list.malware",
            Self::AdguardExtra => "blocker.list.adguard_extra",
            Self::UblockExtra => "blocker.list.ublock_extra",
        }
    }

    /// Resolves a preference key to its optional filter, if any.
    pub fn from_preference_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|filter| filter.preference_key() == key)
    }
}

/// Bounded publisher cache validators, never browsing or profile identifiers.
#[derive(Clone, Debug, Default)]
pub struct FilterValidators {
    /// Last accepted entity tag, used only at the same fixed URL.
    pub etag: Option<String>,
    /// Last accepted modification date, used if no entity tag is available.
    pub last_modified: Option<String>,
}

/// One bounded, untrusted publisher response.
#[derive(Debug)]
pub enum FilterResponse {
    /// Exact cached source is unchanged; the caller must still verify it.
    NotModified,
    /// New bounded source bytes and optional validators.
    Modified {
        /// UTF-8 is not assumed at this transport boundary.
        bytes: Vec<u8>,
        /// Cache hints associated with precisely these bytes.
        validators: FilterValidators,
    },
}

/// Stable transport failure without server-supplied text or response bodies.
#[derive(Clone, Copy, Debug)]
pub struct FilterFetchFailure {
    /// Optional bounded Retry-After delay, in seconds.
    pub retry_after_seconds: Option<u64>,
}
impl std::fmt::Display for FilterFetchFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("official filter request failed")
    }
}
impl std::error::Error for FilterFetchFailure {}
const FAILURE: FilterFetchFailure = FilterFetchFailure {
    retry_after_seconds: None,
};
const MAX_BYTES: usize = 16 * 1024 * 1024;

/// Reusable client without cookies, authorization, redirects or a referrer.
#[derive(Clone)]
pub struct OfficialFilterClient(Client);
impl OfficialFilterClient {
    /// Creates a verified-TLS, system-proxy client with a finite request deadline.
    pub fn new() -> Result<Self, FilterFetchFailure> {
        Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .referer(false)
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .user_agent("Zephium-Filter-Updates/1")
            .build()
            .map(Self)
            .map_err(|_| FAILURE)
    }

    /// Fetches only the selected official source, with a streamed size limit.
    /// A 304 is never treated as source material by this API.
    pub async fn fetch(
        &self,
        source: OfficialFilter,
        cached: Option<&FilterValidators>,
    ) -> Result<FilterResponse, FilterFetchFailure> {
        self.fetch_url(source.url(), cached).await
    }

    /// Fetches one user-enabled optional filter list over HTTPS with the same
    /// strict size, redirect, and header bounds as official lists.
    pub async fn fetch_optional(
        &self,
        source: OptionalFilter,
        cached: Option<&FilterValidators>,
    ) -> Result<FilterResponse, FilterFetchFailure> {
        self.fetch_url(source.url(), cached).await
    }

    async fn fetch_url(
        &self,
        url: &'static str,
        cached: Option<&FilterValidators>,
    ) -> Result<FilterResponse, FilterFetchFailure> {
        let mut request = self
            .0
            .get(url)
            .header(ACCEPT, "text/plain")
            .header(ACCEPT_ENCODING, "identity");
        if let Some(cached) = cached {
            if let Some(etag) = cached.etag.as_deref().filter(|v| valid_header(v)) {
                request = request.header(IF_NONE_MATCH, etag);
            } else if let Some(modified) =
                cached.last_modified.as_deref().filter(|v| valid_header(v))
            {
                request = request.header(IF_MODIFIED_SINCE, modified);
            }
        }
        let response = request.send().await.map_err(|_| FAILURE)?;
        if response.url().as_str() != url {
            return Err(FAILURE);
        }
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(FilterResponse::NotModified);
        }
        if response.status() != StatusCode::OK {
            return Err(FilterFetchFailure {
                retry_after_seconds: response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|h| h.to_str().ok())
                    .and_then(|s| retry_delay(s, std::time::SystemTime::now())),
            });
        }
        if response
            .headers()
            .get(CONTENT_ENCODING)
            .is_some_and(|value| value.as_bytes() != b"identity")
            || response
                .content_length()
                .is_some_and(|n| n > MAX_BYTES as u64)
        {
            return Err(FAILURE);
        }
        let header = |name| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .filter(|s| valid_header(s))
                .map(str::to_owned)
        };
        let validators = FilterValidators {
            etag: header(ETAG),
            last_modified: header(LAST_MODIFIED),
        };
        let mut stream = response.bytes_stream();
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.try_next().await.map_err(|_| FAILURE)? {
            if bytes.len().saturating_add(chunk.len()) > MAX_BYTES {
                return Err(FAILURE);
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.is_empty() {
            return Err(FAILURE);
        }
        Ok(FilterResponse::Modified { bytes, validators })
    }
}
/// A list's `Last modified` header date as a 12-digit UTC version
/// (`YYYYMMDDHHMM`), for lists that publish no version number.
pub fn version_from_date(value: &str) -> Option<String> {
    let date =
        time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc2822).ok()?;
    let date = date.to_offset(time::UtcOffset::UTC);
    (1970..=9999).contains(&date.year()).then(|| {
        format!(
            "{:04}{:02}{:02}{:02}{:02}",
            date.year(),
            u8::from(date.month()),
            date.day(),
            date.hour(),
            date.minute()
        )
    })
}

fn valid_header(value: &str) -> bool {
    !value.is_empty() && value.len() <= 512 && value.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

fn retry_delay(value: &str, now: std::time::SystemTime) -> Option<u64> {
    if !valid_header(value) {
        return None;
    }
    let seconds = value.parse::<u64>().ok().or_else(|| {
        let date =
            time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc2822)
                .ok()?;
        let now = now.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        Some(
            u64::try_from(date.unix_timestamp())
                .ok()?
                .saturating_sub(now),
        )
    })?;
    Some(seconds.clamp(60, 30 * 24 * 60 * 60))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conditional_headers_are_bounded_and_cannot_inject_requests() {
        assert!(valid_header("W/\"abc\""));
        assert!(!valid_header("abc\r\nX-Test: value"));
        assert!(!valid_header(&"a".repeat(513)));
        assert_eq!(retry_delay("3600", std::time::UNIX_EPOCH), Some(3600));
        assert_eq!(
            retry_delay("Thu, 01 Jan 1970 01:00:00 GMT", std::time::UNIX_EPOCH),
            Some(3600)
        );
        assert_eq!(retry_delay("invalid", std::time::UNIX_EPOCH), None);
    }

    #[test]
    fn header_dates_become_utc_versions() {
        assert_eq!(
            version_from_date("Mon, 02 Nov 2026 12:27:09 +0000").as_deref(),
            Some("202611021227")
        );
        assert_eq!(
            version_from_date("Mon, 02 Nov 2026 23:30:00 -0100").as_deref(),
            Some("202611030030")
        );
        assert_eq!(version_from_date("yesterday"), None);
    }

    #[test]
    fn optional_filters_have_https_urls_and_unique_ids() {
        let mut ids = std::collections::HashSet::new();
        for filter in OptionalFilter::ALL {
            assert!(filter.url().starts_with("https://"));
            assert!(ids.insert(filter.id()));
            assert_eq!(
                OptionalFilter::from_preference_key(filter.preference_key()),
                Some(filter)
            );
        }
        assert_eq!(
            OptionalFilter::from_preference_key("blocker.list.unknown"),
            None
        );
    }
}
