//! The HTTP client of one boosted download: timeouts, redirect rule, proxy.

use std::time::Duration;

use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT, ACCEPT_ENCODING, COOKIE, REFERER, USER_AGENT,
};
use reqwest::{redirect, Client, Proxy, RequestBuilder};
use zephium_core::proxy::ProxyKind;

use crate::probe::DeclineReason;
use crate::runtime::BoostRequest;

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
                    .map_err(|_| DeclineReason::Proxy)?;
                builder = builder.no_proxy().proxy(proxy);
            }
            ProxyKind::Socks5 => return Err(DeclineReason::Proxy),
        }
    }
    builder.build().map_err(|_| DeclineReason::Network)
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
}
