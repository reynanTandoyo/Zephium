//! The HTTP client of one boosted download: timeouts, redirect rule, proxy.

use std::time::Duration;

use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT, ACCEPT_ENCODING, COOKIE, REFERER, USER_AGENT,
};
use reqwest::{redirect, Client, NoProxy, Proxy, RequestBuilder};
use zephium_core::proxy::ProxyKind;

use crate::probe::DeclineReason;
use crate::runtime::BoostRequest;

/// User agent sent when the page supplied none. Some servers (Hetzner's
/// speed-test hosts) close the connection without a response to a request
/// that has no `User-Agent` header, and reqwest sends none by default. A
/// page's own user agent, added by [`decorate`], replaces it.
///
/// T-1152: the same hosts also close the connection for a browser user agent
/// (`Mozilla/5.0 ...`) sent without a same-host referer, so a probe that fails
/// on the network is retried by the engine without the page's headers, which
/// leaves exactly this value as the user agent.
pub(crate) const FALLBACK_USER_AGENT: &str = "Zephium-DownloadBooster";

/// Redirect hops followed before a request is refused.
pub(crate) const MAX_REDIRECT_HOPS: usize = 5;

/// May a redirect go from `from_scheme` to `to_scheme`? `hops` counts this
/// hop (the first redirect is hop 1). Never downgrades https to http.
pub(crate) fn allowed_redirect(from_scheme: &str, to_scheme: &str, hops: usize) -> bool {
    if hops > MAX_REDIRECT_HOPS {
        return false;
    }
    let from_https = from_scheme.eq_ignore_ascii_case("https");
    let to_http = to_scheme.eq_ignore_ascii_case("http");
    let to_https = to_scheme.eq_ignore_ascii_case("https");
    (to_http || to_https) && !(from_https && to_http)
}

/// Build the client for one request. A SOCKS proxy declines boosting, since
/// reqwest's SOCKS support is not part of this build.
pub(crate) fn client(request: &BoostRequest) -> Result<Client, DeclineReason> {
    let mut defaults = HeaderMap::new();
    defaults.insert(ACCEPT, HeaderValue::from_static("*/*"));
    defaults.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    let mut builder = Client::builder()
        .user_agent(FALLBACK_USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .default_headers(defaults)
        .redirect(redirect::Policy::custom(|attempt| {
            let hops = attempt.previous().len();
            let from = attempt.previous().last().map(|u| u.scheme().to_owned());
            let allowed = from
                .as_deref()
                .is_some_and(|from| allowed_redirect(from, attempt.url().scheme(), hops));
            if allowed {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }));
    if let Some(proxy) = &request.proxy {
        match proxy.kind {
            ProxyKind::Http => {
                let host = if proxy.host.contains(':') {
                    format!("[{}]", proxy.host)
                } else {
                    proxy.host.clone()
                };
                let proxy = Proxy::all(format!("http://{host}:{}", proxy.port))
                    .map_err(|_| DeclineReason::Proxy)?
                    .no_proxy(NoProxy::from_string(LOOPBACK_HOSTS));
                builder = builder.no_proxy().proxy(proxy);
            }
            ProxyKind::Socks5 => return Err(DeclineReason::Proxy),
        }
    } else if loopback(&request.url) {
        // This machine is never reached through a system proxy, as in the
        // browser itself.
        builder = builder.no_proxy();
    }
    builder.build().map_err(|_| DeclineReason::Network)
}

/// Hosts that are always reached directly, never through a proxy.
const LOOPBACK_HOSTS: &str = "127.0.0.1,::1,localhost";

/// Whether `url` names this machine: `localhost` or a loopback address.
pub(crate) fn loopback(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// Add the page's cookie, user agent and referer when present.
pub(crate) fn decorate(builder: RequestBuilder, request: &BoostRequest) -> RequestBuilder {
    let mut builder = builder;
    if let Some(cookie) = &request.cookie {
        builder = builder.header(COOKIE, cookie);
    }
    if let Some(agent) = &request.user_agent {
        builder = builder.header(USER_AGENT, agent);
    }
    if let Some(referer) = &request.referer {
        builder = builder.header(REFERER, referer);
    }
    builder
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn booster_redirect_refuses_downgrade_and_sixth_hop() {
        assert!(!allowed_redirect("https", "http", 1));
        assert!(allowed_redirect("http", "https", 1));
        assert!(allowed_redirect("https", "https", 1));
        assert!(allowed_redirect("http", "http", 5));
        assert!(allowed_redirect("https", "https", 5));
        assert!(!allowed_redirect("https", "https", 6));
        assert!(!allowed_redirect("http", "http", 6));
        assert!(!allowed_redirect("https", "ftp", 1));
        assert!(!allowed_redirect("http", "file", 1));
    }

    #[test]
    fn booster_fallback_user_agent_is_a_valid_header_value() {
        assert!(!FALLBACK_USER_AGENT.is_empty());
        assert!(HeaderValue::from_str(FALLBACK_USER_AGENT).is_ok());
    }

    #[test]
    fn booster_loopback_hosts_skip_the_proxy() {
        for address in [
            "http://127.0.0.1:8080/file.bin",
            "http://127.4.5.6/file.bin",
            "http://[::1]:8080/file.bin",
            "http://localhost/file.bin",
            "http://LOCALHOST:1/file.bin",
        ] {
            assert!(loopback(&url::Url::parse(address).unwrap()), "{address}");
        }
        for address in [
            "https://example.test/file.bin",
            "http://10.0.0.1/file.bin",
            "http://[::2]/file.bin",
            "http://localhost.example.test/file.bin",
        ] {
            assert!(!loopback(&url::Url::parse(address).unwrap()), "{address}");
        }
        assert!(NoProxy::from_string(LOOPBACK_HOSTS).is_some());
    }
}
