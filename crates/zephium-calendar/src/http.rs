//! The only network boundary of the crate. Everything above it talks to a
//! [`HttpClient`] trait object so tests use fixtures and never the network.

use crate::error::{CalendarError, Result};
use async_trait::async_trait;
use std::fmt;
use url::Url;
use zeroize::Zeroizing;

/// Largest response body read from any calendar server.
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Redirects followed per request.
pub const MAX_REDIRECTS: usize = 5;

/// HTTP methods the calendar protocols use.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Method {
    /// `GET`
    Get,
    /// `PUT`
    Put,
    /// `POST`
    Post,
    /// `PATCH`
    Patch,
    /// `DELETE`
    Delete,
    /// `PROPFIND`
    Propfind,
    /// `REPORT`
    Report,
}

impl Method {
    /// Method token.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Put => "PUT",
            Self::Post => "POST",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Propfind => "PROPFIND",
            Self::Report => "REPORT",
        }
    }
}

/// A password held in memory only as long as needed; never printed.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    /// Wraps a secret.
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    /// The secret text. Keep the borrow short-lived.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(..)")
    }
}

/// HTTP Basic credentials.
#[derive(Clone, Debug)]
pub struct Credentials {
    /// User name.
    pub username: String,
    /// Password.
    pub password: Secret,
}

/// One request. Redirects are handled by [`send`], not by the client.
#[derive(Clone, Debug)]
pub struct HttpRequest {
    /// Method.
    pub method: Method,
    /// Absolute URL.
    pub url: Url,
    /// Extra headers (names are lower-case ASCII).
    pub headers: Vec<(&'static str, String)>,
    /// Request body.
    pub body: Vec<u8>,
    /// Basic credentials, sent only to the origin they were given for.
    pub credentials: Option<Credentials>,
    /// OAuth bearer token, sent only to the origin it was given for.
    pub bearer: Option<Secret>,
    /// When true, the client bypasses any proxy and refuses non-public DNS
    /// answers (used for cross-site redirect hops from a public host).
    pub public_only: bool,
}

impl HttpRequest {
    /// A request without body or credentials.
    pub fn new(method: Method, url: Url) -> Self {
        Self {
            method,
            url,
            headers: Vec::new(),
            body: Vec::new(),
            credentials: None,
            bearer: None,
            public_only: false,
        }
    }

    /// Adds a header.
    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    /// Sets the body and its content type.
    pub fn body(mut self, content_type: &'static str, body: Vec<u8>) -> Self {
        self.headers.push(("content-type", content_type.to_owned()));
        self.body = body;
        self
    }

    /// Sets the OAuth bearer token.
    pub fn bearer(mut self, token: Option<Secret>) -> Self {
        self.bearer = token;
        self
    }

    /// Sets Basic credentials.
    pub fn credentials(mut self, credentials: Option<Credentials>) -> Self {
        self.credentials = credentials;
        self
    }
}

/// A response with every status passed through.
#[derive(Clone, Debug, Default)]
pub struct HttpResponse {
    /// Status code.
    pub status: u16,
    /// Headers with lower-case names.
    pub headers: Vec<(String, String)>,
    /// Body, at most [`MAX_RESPONSE_BYTES`].
    pub body: Vec<u8>,
    /// Address that produced this response after redirects; filled by [`send`].
    pub final_url: Option<Url>,
}

impl HttpResponse {
    /// First header named `name` (lower-case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The body as UTF-8 text.
    pub fn text(&self) -> Result<&str> {
        std::str::from_utf8(&self.body).map_err(|_| CalendarError::Parse)
    }
}

/// Sends one request without following redirects or interpreting status.
#[async_trait]
pub trait HttpClient: Send + Sync {
    /// Executes `request`.
    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse>;
}

/// Accepts `https`, and `http` only for loopback hosts.
pub fn check_url(url: &Url) -> Result<()> {
    match url.scheme() {
        "https" => Ok(()),
        "http" => match url.host() {
            Some(url::Host::Domain(name)) if name.eq_ignore_ascii_case("localhost") => Ok(()),
            Some(url::Host::Ipv4(address)) if address.is_loopback() => Ok(()),
            Some(url::Host::Ipv6(address)) if address.is_loopback() => Ok(()),
            _ => Err(CalendarError::Insecure),
        },
        _ => Err(CalendarError::InvalidInput),
    }
    .and_then(|()| {
        if url.username().is_empty() && url.password().is_none() {
            Ok(())
        } else {
            // Credentials never travel inside the address.
            Err(CalendarError::InvalidInput)
        }
    })
}

/// Turns a `webcal(s)://` or `http(s)://` string into a checked URL.
pub fn parse_address(text: &str) -> Result<Url> {
    let text = text.trim();
    if text.is_empty() || text.len() > 2048 {
        return Err(CalendarError::InvalidInput);
    }
    let lowered = text.to_ascii_lowercase();
    let text = if lowered.starts_with("webcals://") {
        format!("https://{}", &text[10..])
    } else if lowered.starts_with("webcal://") {
        format!("https://{}", &text[9..])
    } else {
        text.to_owned()
    };
    let url = Url::parse(&text).map_err(|_| CalendarError::InvalidInput)?;
    check_url(&url)?;
    Ok(url)
}

/// Whether `url` names a host that is not on the public internet: a literal
/// loopback, private, link-local, unique-local, CGNAT or unspecified address
/// (IPv4-mapped IPv6 judged as IPv4), `localhost` or a `.localhost`, `.local`,
/// `.internal`, `.lan` or `.home.arpa` name, or a name without a dot (an
/// intranet short name). Names are not resolved here, so a public name that
/// points at a private address is not caught.
#[must_use]
pub fn is_private_host(url: &Url) -> bool {
    fn v4(address: std::net::Ipv4Addr) -> bool {
        let [a, b, ..] = address.octets();
        address.is_loopback()
            || address.is_private()
            || address.is_link_local()
            || address.is_unspecified()
            || address.is_broadcast()
            || (a == 100 && (64..=127).contains(&b))
            || a == 0
    }
    match url.host() {
        Some(url::Host::Ipv4(address)) => v4(address),
        Some(url::Host::Ipv6(address)) => {
            if let Some(mapped) = address.to_ipv4_mapped() {
                return v4(mapped);
            }
            let first = address.segments()[0];
            address.is_loopback()
                || address.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
        Some(url::Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            !name.contains('.')
                || name == "localhost"
                || [".localhost", ".local", ".internal", ".lan", ".home.arpa"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
        None => true,
    }
}

/// True for an address that is reachable on the public internet.
/// Same rules as `zephium_mail::remote_images::is_public_ip`; keep both in step.
#[must_use]
pub fn is_public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => public_v4(v4),
        std::net::IpAddr::V6(v6) => public_v6(v6),
    }
}

fn public_v4(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        // 0.0.0.0/8 "this network"
        || a == 0
        // 100.64.0.0/10 carrier-grade NAT
        || (a == 100 && (64..128).contains(&b))
        // 192.0.0.0/24 IETF protocol assignments
        || (a == 192 && b == 0 && c == 0)
        // 198.18.0.0/15 benchmarking
        || (a == 198 && (18..20).contains(&b))
        // 240.0.0.0/4 reserved
        || a >= 240)
}

fn public_v6(ip: std::net::Ipv6Addr) -> bool {
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return false;
    }
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4);
    }
    let s = ip.segments();
    // fc00::/7 unique local, fe80::/10 link local, fec0::/10 site local.
    if s[0] & 0xfe00 == 0xfc00 || s[0] & 0xffc0 == 0xfe80 || s[0] & 0xffc0 == 0xfec0 {
        return false;
    }
    // 2001:db8::/32 documentation, 2001::/32 Teredo, 100::/64 discard.
    if (s[0] == 0x2001 && (s[1] == 0x0db8 || s[1] == 0))
        || (s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0)
    {
        return false;
    }
    // 64:ff9b::/96 NAT64 and 2002::/16 6to4 carry an IPv4 address.
    if s[0] == 0x0064 && s[1] == 0xff9b && s[2..6].iter().all(|part| *part == 0) {
        return public_v4(embedded_v4(s[6], s[7]));
    }
    if s[0] == 0x2002 {
        return public_v4(embedded_v4(s[1], s[2]));
    }
    // ::/8 holds the unspecified, loopback and compatible forms.
    s[0] >> 8 != 0
}

fn embedded_v4(high: u16, low: u16) -> std::net::Ipv4Addr {
    let [a, b] = high.to_be_bytes();
    let [c, d] = low.to_be_bytes();
    std::net::Ipv4Addr::new(a, b, c, d)
}

/// Keeps only socket addresses whose IP passes [`is_public_ip`].
#[must_use]
pub fn public_addresses(addresses: Vec<std::net::SocketAddr>) -> Vec<std::net::SocketAddr> {
    addresses
        .into_iter()
        .filter(|address| is_public_ip(address.ip()))
        .collect()
}

/// The registrable domain of a DNS name: its last two labels, or three under
/// a common two-level suffix (`co.uk`, `com.au`). `None` for an IP address or
/// a name without a dot. A small rule, not the public suffix list: it only has
/// to tell `p12-caldav.icloud.com` from `evil.example.net`.
#[must_use]
pub fn registrable_domain(host: &str) -> Option<String> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') {
        return None;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|label| label.is_empty()) {
        return None;
    }
    let tld = labels[labels.len() - 1];
    let second = labels[labels.len() - 2];
    let two_level = tld.len() == 2
        && matches!(
            second,
            "co" | "com" | "org" | "net" | "gov" | "edu" | "ac" | "ne" | "or"
        );
    let take = if two_level { 3 } else { 2 };
    (labels.len() >= take).then(|| labels[labels.len() - take..].join("."))
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

fn other_site(a: &Url, b: &Url) -> bool {
    a.host_str() != b.host_str()
        && match (
            a.host_str().and_then(registrable_domain),
            b.host_str().and_then(registrable_domain),
        ) {
            (Some(x), Some(y)) => x != y,
            _ => true,
        }
}

/// Sends `request`, following up to [`MAX_REDIRECTS`] redirects. Credentials
/// are dropped when a redirect leaves the origin; a downgrade to plain HTTP
/// is refused. A redirect from a public host to a private, loopback or
/// link-local one is refused ([`is_private_host`]): the address the person
/// typed may be internal, but a server on the internet cannot send the client
/// into the local network. A cross-site redirect from a public host is also
/// marked `public_only` (and stays `public_only` on subsequent hops) so the
/// connection bypasses any proxy and refuses non-public DNS answers. A request
/// that already targets a private host may be redirected to another private
/// host.
pub async fn send(client: &dyn HttpClient, mut request: HttpRequest) -> Result<HttpResponse> {
    for _ in 0..=MAX_REDIRECTS {
        check_url(&request.url)?;
        let response = client.execute(request.clone()).await?;
        let mut response = response;
        response.final_url = Some(request.url.clone());
        if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            return Ok(response);
        }
        let Some(location) = response.header("location") else {
            return Ok(response);
        };
        let next = request
            .url
            .join(location)
            .map_err(|_| CalendarError::Server)?;
        check_url(&next)?;
        if is_private_host(&next) && !is_private_host(&request.url) {
            return Err(CalendarError::Forbidden);
        }
        if !is_private_host(&request.url) && other_site(&request.url, &next) {
            request.public_only = true;
        }
        if !same_origin(&request.url, &next) {
            request.credentials = None;
            request.bearer = None;
        }
        if response.status == 303 && request.method != Method::Get {
            request.method = Method::Get;
            request.body.clear();
            request.headers.retain(|(name, _)| *name != "content-type");
        }
        request.url = next;
    }
    Err(CalendarError::Server)
}

/// Maps a final status to the closed error set. A rate limit (429) is
/// [`CalendarError::Limit`].
pub fn check_status(status: u16) -> Result<()> {
    match status {
        200..=299 => Ok(()),
        401 => Err(CalendarError::Unauthorized),
        403 => Err(CalendarError::Forbidden),
        404 | 410 => Err(CalendarError::NotFound),
        405 | 501 => Err(CalendarError::Unsupported),
        409 | 412 => Err(CalendarError::Conflict),
        413 | 507 => Err(CalendarError::TooLarge),
        429 => Err(CalendarError::Limit),
        _ => Err(CalendarError::Server),
    }
}

/// Resolves a host name and keeps only public addresses, so a cross-site
/// redirect from a public calendar server cannot reach a private network
/// (or use DNS rebinding).
struct PublicOnlyResolver;

impl reqwest::dns::Resolve for PublicOnlyResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(move || {
                std::net::ToSocketAddrs::to_socket_addrs(&(host.as_str(), 0))
                    .map(|addresses| addresses.collect::<Vec<_>>())
            })
            .await
            .map_err(|error| Box::new(error) as Box<dyn std::error::Error + Send + Sync>)??;
            let public = public_addresses(found);
            if public.is_empty() {
                return Err("no public address".into());
            }
            Ok(Box::new(public.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// Production client over `reqwest` with rustls and the system proxy, plus a
/// public-only client without proxy for cross-site redirect hops.
pub struct ReqwestClient {
    client: reqwest::Client,
    public: reqwest::Client,
}

impl ReqwestClient {
    /// Builds the client: no redirects (handled by [`send`]), bounded time.
    pub fn new() -> Result<Self> {
        let builder = || {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(std::time::Duration::from_secs(10))
                .timeout(std::time::Duration::from_secs(45))
                .user_agent("Zephium-Calendar")
        };
        let client = builder().build().map_err(|_| CalendarError::Network)?;
        let public = builder()
            .no_proxy()
            .dns_resolver(std::sync::Arc::new(PublicOnlyResolver))
            .build()
            .map_err(|_| CalendarError::Network)?;
        Ok(Self { client, public })
    }
}

fn map_transport(error: &reqwest::Error) -> CalendarError {
    if error.is_timeout() {
        CalendarError::Timeout
    } else {
        CalendarError::Network
    }
}

#[async_trait]
impl HttpClient for ReqwestClient {
    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse> {
        let method = reqwest::Method::from_bytes(request.method.as_str().as_bytes())
            .map_err(|_| CalendarError::InvalidInput)?;
        let client = if request.public_only {
            &self.public
        } else {
            &self.client
        };
        let mut builder = client.request(method, request.url);
        for (name, value) in request.headers {
            builder = builder.header(name, value);
        }
        if let Some(credentials) = &request.credentials {
            builder =
                builder.basic_auth(&credentials.username, Some(credentials.password.expose()));
        }
        if let Some(token) = &request.bearer {
            builder = builder.bearer_auth(token.expose());
        }
        if !request.body.is_empty() {
            builder = builder.body(request.body);
        }
        let mut response = builder.send().await.map_err(|e| map_transport(&e))?;
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                Some((
                    name.as_str().to_ascii_lowercase(),
                    value.to_str().ok()?.to_owned(),
                ))
            })
            .collect();
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| map_transport(&e))? {
            if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                return Err(CalendarError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(HttpResponse {
            status,
            headers,
            body,
            final_url: None,
        })
    }
}
