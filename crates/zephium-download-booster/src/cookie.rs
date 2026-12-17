//! Fork (T-1005): build a `Cookie` header from cookie facts. WebView2 filters
//! cookies by address itself, but WebKit only lists every cookie, so macOS
//! needs RFC 6265 matching here. Never logs or returns a URL or a value.

use std::fmt;

use url::{Host, Url};

/// Upper bound for the finished header, in bytes.
const MAX_HEADER_BYTES: usize = 8 * 1024;

/// One cookie as the engine read it from the webview cookie store.
#[derive(Clone)]
pub struct CookieFact {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub host_only: bool,
    /// Unix seconds; `None` for a session cookie.
    pub expires: Option<i64>,
}

impl fmt::Debug for CookieFact {
    // The value is a credential: it is never printed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CookieFact")
            .field("name", &self.name)
            .field("value", &"<redacted>")
            .field("domain", &self.domain)
            .field("path", &self.path)
            .field("secure", &self.secure)
            .field("host_only", &self.host_only)
            .field("expires", &self.expires)
            .finish()
    }
}

/// Builds the `Cookie` header value for `url`, or `None` when no cookie
/// applies. `now` is Unix seconds.
pub fn cookie_header(cookies: &[CookieFact], url: &Url, now: i64) -> Option<String> {
    let host = host_of(url)?;
    let secure_scheme = url.scheme() == "https";
    let request_path = match url.path() {
        "" => "/",
        path => path,
    };

    let mut matched: Vec<&CookieFact> = cookies
        .iter()
        .filter(|cookie| {
            is_sendable(cookie)
                && cookie.expires.is_none_or(|expires| expires > now)
                && (secure_scheme || !cookie.secure)
                && domain_matches(cookie, &host)
                && path_matches(effective_path(&cookie.path), request_path)
        })
        .collect();
    // Stable sort: equal path lengths keep their input order.
    matched.sort_by_key(|cookie| std::cmp::Reverse(effective_path(&cookie.path).len()));

    let mut header = String::new();
    for cookie in matched {
        let added = cookie.name.len() + 1 + cookie.value.len();
        let separator = if header.is_empty() { 0 } else { 2 };
        if header.len() + separator + added > MAX_HEADER_BYTES {
            break;
        }
        if separator > 0 {
            header.push_str("; ");
        }
        header.push_str(&cookie.name);
        header.push('=');
        header.push_str(&cookie.value);
    }
    (!header.is_empty()).then_some(header)
}

/// The request host in lowercase, without IPv6 brackets.
fn host_of(url: &Url) -> Option<HostKind> {
    match url.host()? {
        Host::Domain(domain) => Some(HostKind::Domain(domain.to_ascii_lowercase())),
        Host::Ipv4(address) => Some(HostKind::Address(address.to_string())),
        Host::Ipv6(address) => Some(HostKind::Address(address.to_string())),
    }
}

enum HostKind {
    Domain(String),
    /// An IP address only ever matches exactly (RFC 6265 section 5.1.3).
    Address(String),
}

fn is_sendable(cookie: &CookieFact) -> bool {
    let bad = |c: char| matches!(c, ';' | '\r' | '\n' | '\0');
    !cookie.name.is_empty() && !cookie.name.contains(bad) && !cookie.value.contains(bad)
}

fn effective_path(path: &str) -> &str {
    if path.is_empty() {
        "/"
    } else {
        path
    }
}

fn domain_matches(cookie: &CookieFact, host: &HostKind) -> bool {
    let domain = cookie.domain.strip_prefix('.').unwrap_or(&cookie.domain);
    if domain.is_empty() {
        return false;
    }
    match host {
        HostKind::Address(address) => domain.eq_ignore_ascii_case(address),
        HostKind::Domain(host) => {
            if domain.eq_ignore_ascii_case(host) {
                return true;
            }
            if cookie.host_only {
                return false;
            }
            // host must end with '.' + domain.
            host.len() > domain.len()
                && host.as_bytes()[host.len() - domain.len() - 1] == b'.'
                && host[host.len() - domain.len()..].eq_ignore_ascii_case(domain)
        }
    }
}

/// RFC 6265 section 5.1.4 path-match.
fn path_matches(cookie_path: &str, request_path: &str) -> bool {
    if cookie_path == request_path {
        return true;
    }
    let Some(rest) = request_path.strip_prefix(cookie_path) else {
        return false;
    };
    cookie_path.ends_with('/') || rest.starts_with('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_000_000;

    fn fact(name: &str, value: &str, domain: &str, path: &str) -> CookieFact {
        CookieFact {
            name: name.into(),
            value: value.into(),
            domain: domain.into(),
            path: path.into(),
            secure: false,
            host_only: false,
            expires: None,
        }
    }

    fn url(text: &str) -> Url {
        Url::parse(text).expect("test url")
    }

    #[test]
    fn booster_cookie_host_only_does_not_reach_subdomain() {
        let mut host_only = fact("a", "1", "example.com", "/");
        host_only.host_only = true;
        let domain = fact("b", "2", "example.com", "/");
        let cookies = [host_only, domain];
        assert_eq!(
            cookie_header(&cookies, &url("https://sub.example.com/"), NOW).as_deref(),
            Some("b=2")
        );
        assert_eq!(
            cookie_header(&cookies, &url("https://EXAMPLE.com/"), NOW).as_deref(),
            Some("a=1; b=2")
        );
    }

    #[test]
    fn booster_cookie_leading_dot_domain() {
        let cookies = [fact("a", "1", ".example.com", "/")];
        assert!(cookie_header(&cookies, &url("https://example.com/"), NOW).is_some());
        assert!(cookie_header(&cookies, &url("https://x.y.example.com/"), NOW).is_some());
        assert!(cookie_header(&cookies, &url("https://badexample.com/"), NOW).is_none());
        assert!(cookie_header(&cookies, &url("https://example.com.evil.net/"), NOW).is_none());
    }

    #[test]
    fn booster_cookie_ip_host_matches_only_exactly() {
        let cookies = [fact("a", "1", "1.2.3.4", "/"), fact("b", "2", "3.4", "/")];
        assert_eq!(
            cookie_header(&cookies, &url("http://1.2.3.4/"), NOW).as_deref(),
            Some("a=1")
        );
    }

    #[test]
    fn booster_cookie_path_prefix_rules() {
        let cookies = [fact("a", "1", "example.com", "/a")];
        assert!(cookie_header(&cookies, &url("https://example.com/a"), NOW).is_some());
        assert!(cookie_header(&cookies, &url("https://example.com/a/b"), NOW).is_some());
        assert!(cookie_header(&cookies, &url("https://example.com/ab"), NOW).is_none());
        assert!(cookie_header(&cookies, &url("https://example.com/"), NOW).is_none());
        let slash = [fact("a", "1", "example.com", "/a/")];
        assert!(cookie_header(&slash, &url("https://example.com/a/b"), NOW).is_some());
        let empty = [fact("a", "1", "example.com", "")];
        assert!(cookie_header(&empty, &url("https://example.com/x/y"), NOW).is_some());
    }

    #[test]
    fn booster_cookie_secure_not_sent_over_http() {
        let mut cookie = fact("a", "1", "example.com", "/");
        cookie.secure = true;
        let cookies = [cookie];
        assert!(cookie_header(&cookies, &url("http://example.com/"), NOW).is_none());
        assert!(cookie_header(&cookies, &url("https://example.com/"), NOW).is_some());
    }

    #[test]
    fn booster_cookie_expired_is_skipped() {
        let mut expired = fact("a", "1", "example.com", "/");
        expired.expires = Some(NOW);
        let mut later = fact("b", "2", "example.com", "/");
        later.expires = Some(NOW + 1);
        let cookies = [expired, later, fact("c", "3", "example.com", "/")];
        assert_eq!(
            cookie_header(&cookies, &url("https://example.com/"), NOW).as_deref(),
            Some("b=2; c=3")
        );
    }

    #[test]
    fn booster_cookie_bad_characters_are_skipped() {
        let cookies = [
            fact("a;x", "1", "example.com", "/"),
            fact("b", "2;3", "example.com", "/"),
            fact("c", "4\r\n", "example.com", "/"),
            fact("d", "5\0", "example.com", "/"),
            fact("", "6", "example.com", "/"),
            fact("ok", "7", "example.com", "/"),
        ];
        assert_eq!(
            cookie_header(&cookies, &url("https://example.com/"), NOW).as_deref(),
            Some("ok=7")
        );
    }

    #[test]
    fn booster_cookie_header_is_capped_at_8_kib() {
        let cookies: Vec<CookieFact> = (0..20)
            .map(|i| fact(&format!("c{i:02}"), &"v".repeat(1000), "example.com", "/"))
            .collect();
        let header = cookie_header(&cookies, &url("https://example.com/"), NOW).expect("header");
        assert!(header.len() <= 8 * 1024);
        // Each pair is 1004 bytes plus a 2 byte separator: 8 fit, 9 do not.
        assert_eq!(header.matches("; ").count(), 7);
        assert!(header.starts_with("c00="));
    }

    #[test]
    fn booster_cookie_longer_path_comes_first() {
        let cookies = [
            fact("root", "1", "example.com", "/"),
            fact("deep", "2", "example.com", "/a/b"),
            fact("mid", "3", "example.com", "/a"),
            fact("root2", "4", "example.com", "/"),
        ];
        assert_eq!(
            cookie_header(&cookies, &url("https://example.com/a/b/c"), NOW).as_deref(),
            Some("deep=2; mid=3; root=1; root2=4")
        );
    }

    #[test]
    fn booster_cookie_none_when_nothing_matches() {
        assert!(cookie_header(&[], &url("https://example.com/"), NOW).is_none());
        let cookies = [fact("a", "1", "other.com", "/")];
        assert!(cookie_header(&cookies, &url("https://example.com/"), NOW).is_none());
    }

    #[test]
    fn booster_cookie_debug_hides_value() {
        let text = format!("{:?}", fact("a", "secret-value", "example.com", "/"));
        assert!(!text.contains("secret-value"));
    }
}
