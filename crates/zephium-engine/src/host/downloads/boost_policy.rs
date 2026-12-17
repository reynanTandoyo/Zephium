//! Fork (T-986): which downloads may be taken over by the booster. Pure rules,
//! no native types; the platform code supplies the facts. Never prints a URL
//! or a cookie.

use std::fmt;

use zephium_core::downloads::DownloadPreferences;
use zephium_download_booster::plan::MIN_BOOST_BYTES;
use zephium_download_booster::probe::DeclineReason;

/// Longest address the booster accepts.
const MAX_URL_BYTES: usize = 8192;
/// Longest declared content type kept.
const MAX_MIME_BYTES: usize = 128;
/// Most downloads boosted at the same time.
const MAX_BOOSTING: usize = 4;

/// A download the booster may take over: its address and what the page
/// announced about it.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct BoostCandidate {
    pub(super) url: String,
    pub(super) total: Option<u64>,
    pub(super) mime: Option<String>,
}

impl fmt::Debug for BoostCandidate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoostCandidate")
            .field("total", &self.total)
            .finish_non_exhaustive()
    }
}

/// The page's request headers the booster repeats.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct BoostHeaders {
    pub(super) cookie: Option<String>,
    pub(super) user_agent: Option<String>,
}

impl fmt::Debug for BoostHeaders {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoostHeaders")
            .field("cookie", &self.cookie.is_some())
            .field("user_agent", &self.user_agent.is_some())
            .finish()
    }
}

/// `Some` only for a plain http(s) address with a host and no credentials, of
/// bounded length. A known size below the booster's floor is still a candidate:
/// `admit` declines it as `small`, so the log names the real reason.
pub(super) fn candidate(
    uri: &str,
    total: Option<u64>,
    mime: Option<String>,
) -> Option<BoostCandidate> {
    if uri.len() > MAX_URL_BYTES {
        return None;
    }
    let parsed = url::Url::parse(uri).ok()?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none_or(str::is_empty)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    let mime = mime
        .map(|mime| clip(mime.trim(), MAX_MIME_BYTES).to_owned())
        .filter(|mime| !mime.is_empty());
    Some(BoostCandidate {
        url: uri.to_owned(),
        total,
        mime,
    })
}

/// The longest prefix of `text` of at most `limit` bytes that ends on a
/// character boundary.
fn clip(text: &str, limit: usize) -> &str {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Whether this download may be boosted now; otherwise the first reason it
/// may not, in this order: private window, switched off, not a candidate,
/// a known size below the floor, too many boosted already, a proxy the
/// booster cannot use.
pub(super) fn admit(
    private: bool,
    preferences: &DownloadPreferences,
    candidate: Option<&BoostCandidate>,
    boosting_now: usize,
    socks_proxy: bool,
) -> Result<(), DeclineReason> {
    if private {
        return Err(DeclineReason::Private);
    }
    if preferences.booster_off {
        return Err(DeclineReason::Off);
    }
    let Some(candidate) = candidate else {
        return Err(DeclineReason::Scheme);
    };
    if candidate.total.is_some_and(|total| total < MIN_BOOST_BYTES) {
        return Err(DeclineReason::Small);
    }
    if boosting_now >= MAX_BOOSTING {
        return Err(DeclineReason::Busy);
    }
    if socks_proxy {
        return Err(DeclineReason::Proxy);
    }
    Ok(())
}

/// One diagnostics line per refusal; the reason is a closed name.
pub(super) fn note_declined(reason: DeclineReason) {
    crate::diagnostics::note(format_args!(
        "downloads: boost declined ({})",
        reason.name()
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET_URL: &str = "https://files.example.test/big.iso?token=SECRETTOKEN";
    const MIB: u64 = 1024 * 1024;

    #[test]
    fn boost_policy_candidate_refuses_other_schemes_credentials_and_long_urls() {
        for uri in [
            "data:text/plain;base64,AAAA",
            "blob:https://example.test/1234",
            "ftp://example.test/big.iso",
            "https://user:pass@example.test/big.iso",
            "https://user@example.test/big.iso",
            "not a url",
        ] {
            assert!(candidate(uri, None, None).is_none(), "{uri}");
        }
        let long = format!("https://example.test/{}", "a".repeat(9000));
        assert!(long.len() > 8192);
        assert!(candidate(&long, None, None).is_none());
    }

    #[test]
    fn boost_policy_candidate_accepts_unknown_small_and_large_totals_and_clips_the_type() {
        let unknown = candidate(SECRET_URL, None, None).unwrap();
        assert_eq!(unknown.url, SECRET_URL);
        assert_eq!(unknown.total, None);
        // A known size below the floor stays a candidate; admit names it 'small'.
        let small = candidate(SECRET_URL, Some(MIB), None).unwrap();
        assert_eq!(small.total, Some(MIB));
        assert!(candidate(SECRET_URL, Some(MIN_BOOST_BYTES - 1), None).is_some());
        assert!(candidate("http://example.test/big.iso", Some(MIN_BOOST_BYTES), None).is_some());
        let long_mime = format!("  application/{}  ", "x".repeat(300));
        let clipped = candidate(SECRET_URL, None, Some(long_mime)).unwrap();
        assert_eq!(clipped.mime.unwrap().len(), 128);
        let blank = candidate(SECRET_URL, None, Some("   ".into())).unwrap();
        assert_eq!(blank.mime, None);
        // A multi-byte type is cut on a character boundary.
        let wide = candidate(SECRET_URL, None, Some("é".repeat(100))).unwrap();
        assert!(wide.mime.unwrap().len() <= 128);
    }

    #[test]
    fn boost_policy_admit_returns_each_reason_in_order() {
        let on = DownloadPreferences::default();
        let off = DownloadPreferences {
            booster_off: true,
            ..DownloadPreferences::default()
        };
        let found = candidate(SECRET_URL, None, None);
        assert_eq!(admit(false, &on, found.as_ref(), 0, false), Ok(()));
        assert_eq!(admit(false, &on, found.as_ref(), 3, false), Ok(()));
        // Everything wrong at once: the first rule in order answers.
        assert_eq!(
            admit(true, &off, None, 9, true),
            Err(DeclineReason::Private)
        );
        assert_eq!(admit(false, &off, None, 9, true), Err(DeclineReason::Off));
        assert_eq!(admit(false, &on, None, 9, true), Err(DeclineReason::Scheme));
        assert_eq!(
            admit(false, &on, found.as_ref(), 4, true),
            Err(DeclineReason::Busy)
        );
        assert_eq!(
            admit(false, &on, found.as_ref(), 0, true),
            Err(DeclineReason::Proxy)
        );
    }

    #[test]
    fn boost_policy_admit_names_a_known_small_size_before_busy_and_proxy() {
        let on = DownloadPreferences::default();
        let off = DownloadPreferences {
            booster_off: true,
            ..DownloadPreferences::default()
        };
        let small = candidate(SECRET_URL, Some(MIN_BOOST_BYTES - 1), None);
        let floor = candidate(SECRET_URL, Some(MIN_BOOST_BYTES), None);
        assert_eq!(
            admit(false, &on, small.as_ref(), 0, false),
            Err(DeclineReason::Small)
        );
        assert_eq!(
            admit(false, &on, small.as_ref(), 9, true),
            Err(DeclineReason::Small)
        );
        assert_eq!(
            admit(true, &on, small.as_ref(), 0, false),
            Err(DeclineReason::Private)
        );
        assert_eq!(
            admit(false, &off, small.as_ref(), 0, false),
            Err(DeclineReason::Off)
        );
        assert_eq!(
            admit(false, &on, None, 0, false),
            Err(DeclineReason::Scheme)
        );
        assert_eq!(admit(false, &on, floor.as_ref(), 0, false), Ok(()));
    }

    #[test]
    fn boost_policy_debug_never_prints_the_url_or_the_cookie() {
        let found = candidate(SECRET_URL, None, Some("application/zip".into())).unwrap();
        let text = format!("{found:?}");
        assert!(!text.contains("example.test") && !text.contains("SECRETTOKEN"));
        let headers = BoostHeaders {
            cookie: Some("session=SECRETCOOKIE".into()),
            user_agent: Some("SecretAgent/1".into()),
        };
        let text = format!("{headers:?}");
        assert!(!text.contains("SECRETCOOKIE") && !text.contains("SecretAgent"));
    }

    #[test]
    fn boost_policy_decline_names_are_closed_words() {
        for reason in [
            DeclineReason::Private,
            DeclineReason::Off,
            DeclineReason::Scheme,
            DeclineReason::Small,
            DeclineReason::Busy,
            DeclineReason::Proxy,
        ] {
            assert!(reason.name().chars().all(|c| c.is_ascii_lowercase()));
        }
        note_declined(DeclineReason::Off);
    }
}
