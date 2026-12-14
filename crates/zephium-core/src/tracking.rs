//! Fork (T-955): strip known tracking query parameters from web navigations.

use std::sync::atomic::{AtomicBool, Ordering};

use url::Url;

static STRIP_TRACKING_ENABLED: AtomicBool = AtomicBool::new(true);

/// Update the process-wide tracking-parameter stripping toggle (mirrors
/// `privacy.strip-tracking`, default on).
pub fn set_strip_tracking_enabled(enabled: bool) {
    STRIP_TRACKING_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Whether tracking-parameter stripping is currently enabled.
pub fn is_strip_tracking_enabled() -> bool {
    STRIP_TRACKING_ENABLED.load(Ordering::Relaxed)
}

const EXACT_PARAMS: &[&str] = &[
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "mc_cid", "mc_eid", "igshid",
    "yclid", "_hsenc", "_hsmsi",
];

const PREFIX_PARAMS: &[&str] = &["utm_", "oly_", "vero_"];

/// Hosts where rewriting query parameters is known to break sign-in or
/// authentication flows.
const EXEMPT_HOSTS: &[&str] = &[
    "accounts.google.com",
    "login.microsoftonline.com",
    "login.live.com",
    "appleid.apple.com",
    "auth0.com",
];

fn host_matches(host: &str, domain: &str) -> bool {
    host.eq_ignore_ascii_case(domain)
        || (host.len() > domain.len()
            && host
                .get(host.len() - domain.len() - 1..)
                .is_some_and(|tail| {
                    tail.starts_with('.') && tail[1..].eq_ignore_ascii_case(domain)
                }))
}

fn is_exempt(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return true;
    };
    EXEMPT_HOSTS.iter().any(|exempt| host_matches(host, exempt))
}

fn is_tracking_param(key: &str, host: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    if PREFIX_PARAMS
        .iter()
        .any(|prefix| lower.starts_with(prefix) && lower.len() > prefix.len())
    {
        return true;
    }
    if EXACT_PARAMS.iter().any(|param| lower == *param) {
        return true;
    }
    if lower == "ref_src" && (host_matches(host, "twitter.com") || host_matches(host, "x.com")) {
        return true;
    }
    false
}

/// Remove known tracking parameters from `url`, preserving the order of all
/// remaining query parameters and leaving the fragment untouched.
///
/// Returns `Some((clean_url, removed_count))` if at least one parameter was
/// stripped, or `None` if the URL is unchanged, non-HTTP(S), or exempt.
pub fn strip_tracking_counted(url: &Url) -> Option<(Url, usize)> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if url.query().is_none() || is_exempt(url) {
        return None;
    }
    let host = url.host_str()?;
    let mut kept: Vec<(String, String)> = Vec::new();
    let mut removed = 0usize;
    for (key, value) in url.query_pairs() {
        if is_tracking_param(&key, host) {
            removed += 1;
        } else {
            kept.push((key.into_owned(), value.into_owned()));
        }
    }
    if removed == 0 {
        return None;
    }
    let mut clean = url.clone();
    if kept.is_empty() {
        clean.set_query(None);
    } else {
        clean.query_pairs_mut().clear().extend_pairs(kept);
    }
    Some((clean, removed))
}

/// Pure tracking-parameter stripper returning the cleaned `Url` when any
/// tracking parameter was removed.
pub fn strip_tracking(url: &Url) -> Option<Url> {
    strip_tracking_counted(url).map(|(clean, _)| clean)
}

/// Convenience wrapper for string URLs; malformed URLs return `None`.
pub fn strip_tracking_str(raw: &str) -> Option<(String, usize)> {
    let parsed = Url::parse(raw).ok()?;
    let (clean, count) = strip_tracking_counted(&parsed)?;
    Some((clean.into(), count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracking_strips_known_params_and_preserves_order_and_fragment() {
        let url = Url::parse(
            "https://example.com/article?b=2&utm_source=news&a=1&fbclid=xyz&gclid=123#section-3",
        )
        .unwrap();
        let (clean, count) = strip_tracking_counted(&url).expect("should strip");
        assert_eq!(count, 3);
        assert_eq!(
            clean.as_str(),
            "https://example.com/article?b=2&a=1#section-3"
        );
        // Idempotent
        assert!(strip_tracking(&clean).is_none());
    }

    #[test]
    fn tracking_removes_query_when_only_tracking_params() {
        let url = Url::parse("https://example.com/page?utm_medium=email&msclkid=abc#top").unwrap();
        let clean = strip_tracking(&url).expect("should strip");
        assert_eq!(clean.as_str(), "https://example.com/page#top");
    }

    #[test]
    fn tracking_strips_prefixes_and_twitter_ref_src() {
        let url =
            Url::parse("https://x.com/user/status/1?ref_src=twsrc&oly_enc_id=1&vero_id=2&s=20")
                .unwrap();
        let (clean, count) = strip_tracking_counted(&url).expect("should strip");
        assert_eq!(count, 3);
        assert_eq!(clean.as_str(), "https://x.com/user/status/1?s=20");

        // ref_src on non-twitter host is kept
        let other = Url::parse("https://example.com/?ref_src=keep").unwrap();
        assert!(strip_tracking(&other).is_none());
    }

    #[test]
    fn tracking_exempt_hosts_and_non_http_untouched() {
        let exempt = Url::parse("https://accounts.google.com/o/oauth2?utm_source=x").unwrap();
        assert!(strip_tracking(&exempt).is_none());

        let mailto = Url::parse("mailto:test@example.com?utm_source=x").unwrap();
        assert!(strip_tracking(&mailto).is_none());

        assert!(strip_tracking_str("not a valid url").is_none());
    }
}
