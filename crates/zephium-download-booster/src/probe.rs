//! Probe judge: decides from the answer to `Range: bytes=0-0` whether a
//! download may be boosted. No network here; the runtime supplies the facts.

use crate::journal::Validator;
use crate::plan::MIN_BOOST_BYTES;

/// Why a download is left to the normal path. Names go into diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclineReason {
    Small,
    NoRanges,
    NoValidator,
    Mismatch,
    Refused,
    Timeout,
    Network,
    Private,
    Off,
    Busy,
    Proxy,
    Scheme,
}

impl DeclineReason {
    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::NoRanges => "no-ranges",
            Self::NoValidator => "no-validator",
            Self::Mismatch => "mismatch",
            Self::Refused => "refused",
            Self::Timeout => "timeout",
            Self::Network => "network",
            Self::Private => "private",
            Self::Off => "off",
            Self::Busy => "busy",
            Self::Proxy => "proxy",
            Self::Scheme => "scheme",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProbeVerdict {
    Boost { total: u64, validator: Validator },
    Decline(DeclineReason),
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
}

/// Parse exactly `bytes 0-0/N` with a decimal `N`.
fn parse_content_range(value: &str) -> Option<u64> {
    let total = value.strip_prefix("bytes 0-0/")?;
    if total.is_empty() || !total.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    total.parse().ok()
}

fn essence(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn usable(value: Option<&str>) -> Option<String> {
    value
        .filter(|v| {
            !v.is_empty() && v.len() <= 256 && v.bytes().all(|b| (0x20..=0x7e).contains(&b))
        })
        .map(str::to_owned)
}

/// Judge the answer to the probe request.
pub fn judge(
    status: u16,
    headers: &[(String, String)],
    expected_total: Option<u64>,
    expected_mime: Option<&str>,
) -> ProbeVerdict {
    use DeclineReason::*;
    match status {
        206 => {}
        200 => return ProbeVerdict::Decline(NoRanges),
        _ => return ProbeVerdict::Decline(Refused),
    }
    let Some(total) = header(headers, "content-range").and_then(parse_content_range) else {
        return ProbeVerdict::Decline(Mismatch);
    };
    if total < MIN_BOOST_BYTES {
        return ProbeVerdict::Decline(Small);
    }
    if expected_total.is_some_and(|t| t != total) {
        return ProbeVerdict::Decline(Mismatch);
    }
    if let (Some(expected), Some(actual)) = (expected_mime, header(headers, "content-type")) {
        if !expected.trim().is_empty() && !actual.is_empty() && essence(expected) != essence(actual)
        {
            return ProbeVerdict::Decline(Mismatch);
        }
    }
    let etag = usable(header(headers, "etag"));
    let last_modified = usable(header(headers, "last-modified"));
    let validator = Validator {
        etag,
        last_modified,
    };
    if validator.if_range().is_none() {
        return ProbeVerdict::Decline(NoValidator);
    }
    ProbeVerdict::Boost { total, validator }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    fn h(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn ok_headers() -> Vec<(String, String)> {
        h(&[
            ("Content-Range", "bytes 0-0/10485760"),
            ("ETag", "\"abc\""),
            ("Last-Modified", "Wed, 21 Oct 2015 07:28:00 GMT"),
            ("Content-Type", "application/zip"),
        ])
    }

    #[test]
    fn booster_judge_boosts_206() {
        let v = judge(206, &ok_headers(), Some(10 * MIB), Some("application/zip"));
        assert_eq!(
            v,
            ProbeVerdict::Boost {
                total: 10 * MIB,
                validator: Validator {
                    etag: Some("\"abc\"".into()),
                    last_modified: Some("Wed, 21 Oct 2015 07:28:00 GMT".into()),
                },
            }
        );
    }

    #[test]
    fn booster_judge_header_names_are_case_insensitive() {
        let headers = h(&[("content-range", "bytes 0-0/10485760"), ("etag", "\"abc\"")]);
        assert!(matches!(
            judge(206, &headers, None, None),
            ProbeVerdict::Boost { .. }
        ));
    }

    #[test]
    fn booster_judge_status_codes() {
        assert_eq!(
            judge(200, &ok_headers(), None, None),
            ProbeVerdict::Decline(DeclineReason::NoRanges)
        );
        for status in [403, 404, 416, 429, 500, 503, 302] {
            assert_eq!(
                judge(status, &ok_headers(), None, None),
                ProbeVerdict::Decline(DeclineReason::Refused),
                "{status}"
            );
        }
    }

    #[test]
    fn booster_judge_bad_content_range() {
        for value in [
            "bytes */123",
            "bytes 0-0/abc",
            "bytes 0-0/",
            "bytes 0-1/10485760",
            "bytes 0-0/+10485760",
            "items 0-0/10485760",
        ] {
            let headers = h(&[("Content-Range", value), ("ETag", "\"abc\"")]);
            assert_eq!(
                judge(206, &headers, None, None),
                ProbeVerdict::Decline(DeclineReason::Mismatch),
                "{value}"
            );
        }
        let headers = h(&[("ETag", "\"abc\"")]);
        assert_eq!(
            judge(206, &headers, None, None),
            ProbeVerdict::Decline(DeclineReason::Mismatch)
        );
    }

    #[test]
    fn booster_judge_small_file() {
        let headers = h(&[("Content-Range", "bytes 0-0/4194303"), ("ETag", "\"abc\"")]);
        assert_eq!(
            judge(206, &headers, None, None),
            ProbeVerdict::Decline(DeclineReason::Small)
        );
        let headers = h(&[("Content-Range", "bytes 0-0/4194304"), ("ETag", "\"abc\"")]);
        assert!(matches!(
            judge(206, &headers, None, None),
            ProbeVerdict::Boost { .. }
        ));
    }

    #[test]
    fn booster_judge_total_mismatch() {
        assert_eq!(
            judge(206, &ok_headers(), Some(10 * MIB + 1), None),
            ProbeVerdict::Decline(DeclineReason::Mismatch)
        );
    }

    #[test]
    fn booster_judge_mime_mismatch_ignores_parameters() {
        let headers = h(&[
            ("Content-Range", "bytes 0-0/10485760"),
            ("ETag", "\"abc\""),
            ("Content-Type", "Text/HTML; charset=utf-8"),
        ]);
        assert_eq!(
            judge(206, &headers, None, Some("application/zip")),
            ProbeVerdict::Decline(DeclineReason::Mismatch)
        );
        assert!(matches!(
            judge(206, &headers, None, Some("text/html")),
            ProbeVerdict::Boost { .. }
        ));
        assert!(matches!(
            judge(206, &headers, None, Some("TEXT/HTML; charset=iso-8859-1")),
            ProbeVerdict::Boost { .. }
        ));
    }

    #[test]
    fn booster_judge_unknown_mime_is_not_a_mismatch() {
        let headers = h(&[("Content-Range", "bytes 0-0/10485760"), ("ETag", "\"abc\"")]);
        assert!(matches!(
            judge(206, &headers, None, Some("application/zip")),
            ProbeVerdict::Boost { .. }
        ));
    }

    #[test]
    fn booster_judge_weak_etag_needs_last_modified() {
        let weak = h(&[
            ("Content-Range", "bytes 0-0/10485760"),
            ("ETag", "W/\"abc\""),
        ]);
        assert_eq!(
            judge(206, &weak, None, None),
            ProbeVerdict::Decline(DeclineReason::NoValidator)
        );
        let both = h(&[
            ("Content-Range", "bytes 0-0/10485760"),
            ("ETag", "W/\"abc\""),
            ("Last-Modified", "Wed, 21 Oct 2015 07:28:00 GMT"),
        ]);
        assert!(matches!(
            judge(206, &both, None, None),
            ProbeVerdict::Boost { .. }
        ));
        let none = h(&[("Content-Range", "bytes 0-0/10485760")]);
        assert_eq!(
            judge(206, &none, None, None),
            ProbeVerdict::Decline(DeclineReason::NoValidator)
        );
    }

    #[test]
    fn booster_decline_names_are_kebab_case() {
        use DeclineReason::*;
        let all = [
            (Small, "small"),
            (NoRanges, "no-ranges"),
            (NoValidator, "no-validator"),
            (Mismatch, "mismatch"),
            (Refused, "refused"),
            (Timeout, "timeout"),
            (Network, "network"),
            (Private, "private"),
            (Off, "off"),
            (Busy, "busy"),
            (Proxy, "proxy"),
            (Scheme, "scheme"),
        ];
        for (reason, name) in all {
            assert_eq!(reason.name(), name);
        }
    }
}
