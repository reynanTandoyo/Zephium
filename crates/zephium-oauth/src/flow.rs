//! The authorization code flow with PKCE for a native public client: open
//! the system browser at the consent page, receive the redirect on the
//! loopback listener, check `state`, exchange the code, and later refresh.

use std::fmt;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use serde::Deserialize;
use tokio::sync::Notify;
use zeroize::Zeroizing;

use crate::error::{OAuthError, Result};
use crate::http::{HttpClient, MAX_BODY_BYTES};
use crate::loopback::Loopback;
use crate::pkce;
use crate::provider::{client_secret_ok, ClientConfig, Provider, Purpose};
use crate::token::{parse_response, TokenSet};

/// How long a person gets to finish consent.
pub const DEFAULT_WAIT: Duration = Duration::from_secs(180);

/// Opens a URL in the system browser. The desktop implements this with the
/// platform's own opener; tests record the URL.
pub trait BrowserOpener: Send + Sync {
    /// Opens `url`; false when it could not be opened.
    fn open(&self, url: &str) -> bool;
}

/// What a completed sign-in produced. Secrets are wiped on drop.
pub struct Grant {
    /// Who signed in.
    pub config: ClientConfig,
    /// The client secret the person supplied, if any (Google desktop clients).
    pub client_secret: Option<Zeroizing<String>>,
    /// The first access token. Memory only.
    pub access_token: Zeroizing<String>,
    /// The refresh token: goes to the vault, nowhere else.
    pub refresh_token: Zeroizing<String>,
    /// Access token lifetime.
    pub lifetime: Duration,
    /// What the grant covers.
    pub purposes: Vec<Purpose>,
    /// The signed-in email address from the `id_token`, if present and valid.
    /// Kept in memory only; never logged or stored in the vault.
    pub account_email: Option<String>,
}

impl fmt::Debug for Grant {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Grant")
            .field("provider", &self.config.provider)
            .finish_non_exhaustive()
    }
}

/// One sign-in to perform.
#[derive(Clone, Copy, Debug)]
pub struct SignInRequest<'a> {
    /// Provider, client ID, tenant.
    pub config: &'a ClientConfig,
    /// The client secret, only when the provider insists on one.
    pub client_secret: Option<&'a str>,
    /// What to ask permission for.
    pub purposes: &'a [Purpose],
    /// How long to wait for consent.
    pub wait: Duration,
}

impl ClientConfig {
    /// The host name in the redirect URI. Microsoft matches the registered
    /// `http://localhost` (port ignored) and does not treat `127.0.0.1` as
    /// the same; Google's desktop clients use `127.0.0.1`. The listener
    /// itself only ever binds `127.0.0.1`.
    #[must_use]
    pub fn redirect_host(&self) -> &'static str {
        match self.provider {
            Provider::Microsoft => "localhost",
            Provider::Google => "127.0.0.1",
        }
    }
}

/// Builds the consent URL.
pub fn authorization_url(
    config: &ClientConfig,
    purposes: &[Purpose],
    redirect_uri: &str,
    state: &str,
    challenge: &str,
) -> Result<String> {
    config.validate()?;
    let mut url =
        url::Url::parse(&config.authorize_endpoint()).map_err(|_| OAuthError::InvalidInput)?;
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("client_id", &config.client_id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("scope", &config.sign_in_scopes(purposes))
            .append_pair("state", state)
            .append_pair("code_challenge", challenge)
            .append_pair("code_challenge_method", "S256");
        match config.provider {
            Provider::Google => {
                // Without these Google may issue no refresh token.
                query
                    .append_pair("access_type", "offline")
                    .append_pair("prompt", "consent");
            }
            Provider::Microsoft => {
                query.append_pair("response_mode", "query");
            }
        }
    }
    Ok(url.into())
}

fn base_form(
    config: &ClientConfig,
    client_secret: Option<&str>,
    grant_type: &str,
) -> Vec<(String, String)> {
    let mut form = vec![
        ("grant_type".to_owned(), grant_type.to_owned()),
        ("client_id".to_owned(), config.client_id.clone()),
    ];
    if let Some(secret) = client_secret {
        form.push(("client_secret".to_owned(), secret.to_owned()));
    }
    form
}

/// The authorization-code exchange request body. Microsoft personal
/// accounts refuse a redemption without `scope` (AADSTS70011), and the token
/// serves one resource, so the scope names the first purpose plus the identity
/// scopes; the grant caches that token for that purpose. Google takes none.
#[must_use]
pub fn exchange_form(
    config: &ClientConfig,
    client_secret: Option<&str>,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
    first: Purpose,
) -> Vec<(String, String)> {
    let mut form = base_form(config, client_secret, "authorization_code");
    form.push(("code".to_owned(), code.to_owned()));
    form.push(("redirect_uri".to_owned(), redirect_uri.to_owned()));
    form.push(("code_verifier".to_owned(), verifier.to_owned()));
    if config.provider == Provider::Microsoft {
        form.push(("scope".to_owned(), config.sign_in_scopes(&[first])));
    }
    form
}

/// The refresh request body. Microsoft issues one access token per
/// resource, so the scope names the one wanted; Google's covers all grants.
#[must_use]
pub fn refresh_form(
    config: &ClientConfig,
    client_secret: Option<&str>,
    refresh_token: &str,
    purpose: Purpose,
) -> Vec<(String, String)> {
    let mut form = base_form(config, client_secret, "refresh_token");
    form.push(("refresh_token".to_owned(), refresh_token.to_owned()));
    if config.provider == Provider::Microsoft {
        form.push(("scope".to_owned(), config.scopes(&[purpose])));
    }
    form
}

/// Runs the whole sign-in. `cancel` aborts the wait ([`OAuthError::Cancelled`]).
pub async fn sign_in(
    http: &dyn HttpClient,
    opener: &dyn BrowserOpener,
    request: SignInRequest<'_>,
    cancel: &Notify,
) -> Result<Grant> {
    request.config.validate()?;
    if request.purposes.is_empty() || request.client_secret.is_some_and(|s| !client_secret_ok(s)) {
        return Err(OAuthError::InvalidInput);
    }
    let loopback = Loopback::bind().await?;
    let redirect_uri = loopback.redirect_uri_for(request.config.redirect_host());
    let verifier = pkce::verifier()?;
    let state = pkce::state()?;
    let url = authorization_url(
        request.config,
        request.purposes,
        &redirect_uri,
        &state,
        &pkce::challenge(&verifier),
    )?;
    if !opener.open(&url) {
        return Err(OAuthError::BrowserUnavailable);
    }
    let code = loopback.receive(&state, request.wait, cancel).await?;
    let Some(&first) = request.purposes.first() else {
        return Err(OAuthError::InvalidInput);
    };
    let form = exchange_form(
        request.config,
        request.client_secret,
        &code,
        &redirect_uri,
        &verifier,
        first,
    );
    let token_endpoint = request.config.token_endpoint();
    let response = tokio::select! {
        () = cancel.notified() => return Err(OAuthError::Cancelled),
        result = http.post_form(&token_endpoint, form) => result?,
    };
    let tokens = parse_response(&response)?;
    // A Google answer that names its scopes and leaves one of the requested
    // permissions out means the person did not tick that box: refuse the
    // sign-in. An answer without a scope field is accepted as before.
    let missing = tokens
        .granted_scopes
        .as_deref()
        .is_some_and(|granted| request.config.missing_permission(request.purposes, granted));
    if missing {
        return Err(OAuthError::MissingPermission);
    }
    // Without a refresh token the sign-in would not outlive the access token.
    let refresh_token = tokens.refresh_token.ok_or(OAuthError::Protocol)?;
    let account_email = extract_id_token_email(&response.body, request.config);
    Ok(Grant {
        config: request.config.clone(),
        client_secret: request.client_secret.map(|s| Zeroizing::new(s.to_owned())),
        access_token: tokens.access_token,
        refresh_token,
        lifetime: tokens.lifetime,
        purposes: request.purposes.to_vec(),
        account_email,
    })
}

const MAX_ID_TOKEN_BYTES: usize = 16 * 1024;
const MAX_EMAIL_BYTES: usize = 254;

#[derive(Deserialize)]
struct RawIdToken {
    id_token: Option<String>,
}

#[derive(Deserialize)]
struct IdTokenClaims {
    iss: Option<String>,
    aud: Option<serde_json::Value>,
    email: Option<String>,
    email_verified: Option<bool>,
    preferred_username: Option<String>,
}

fn email_claim_ok(email: &str) -> bool {
    let trimmed = email.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_EMAIL_BYTES {
        return false;
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_graphic() && !b.is_ascii_whitespace())
}

fn issuer_ok(provider: Provider, iss: &str) -> bool {
    match provider {
        Provider::Google => iss == "https://accounts.google.com" || iss == "accounts.google.com",
        Provider::Microsoft => {
            iss.starts_with("https://login.microsoftonline.com/") && iss.ends_with("/v2.0")
        }
    }
}

fn audience_ok(aud: &serde_json::Value, client_id: &str) -> bool {
    match aud {
        serde_json::Value::String(value) => value == client_id,
        serde_json::Value::Array(items) => items
            .iter()
            .any(|item| item.as_str().is_some_and(|value| value == client_id)),
        _ => false,
    }
}

/// Extracts the signed-in email address from the `id_token` in a token
/// response. Only used as an identity hint for matching the typed address;
/// any missing, oversized, or malformed token returns `None` without failing
/// sign-in.
fn extract_id_token_email(body: &[u8], config: &ClientConfig) -> Option<String> {
    if body.len() > MAX_BODY_BYTES {
        return None;
    }
    let raw: RawIdToken = serde_json::from_slice(body).ok()?;
    let id_token = raw.id_token?;
    if id_token.is_empty() || id_token.len() > MAX_ID_TOKEN_BYTES {
        return None;
    }
    let mut parts = id_token.split('.');
    let header = parts.next()?;
    let payload = parts.next()?;
    let signature = parts.next()?;
    if parts.next().is_some() || header.is_empty() || payload.is_empty() || signature.is_empty() {
        return None;
    }
    let decoded = URL_SAFE_NO_PAD.decode(payload).ok()?;
    if decoded.len() > MAX_ID_TOKEN_BYTES {
        return None;
    }
    let claims: IdTokenClaims = serde_json::from_slice(&decoded).ok()?;
    let iss = claims.iss.as_deref()?;
    if !issuer_ok(config.provider, iss) {
        return None;
    }
    let aud = claims.aud.as_ref()?;
    if !audience_ok(aud, &config.client_id) {
        return None;
    }
    let candidate = match config.provider {
        Provider::Google => {
            if claims.email_verified != Some(true) {
                return None;
            }
            claims.email?
        }
        Provider::Microsoft => claims.email.or(claims.preferred_username)?,
    };
    let trimmed = candidate.trim();
    email_claim_ok(trimmed).then(|| trimmed.to_owned())
}

/// Exchanges a refresh token for a new access token.
pub async fn refresh(
    http: &dyn HttpClient,
    config: &ClientConfig,
    client_secret: Option<&str>,
    refresh_token: &str,
    purpose: Purpose,
) -> Result<TokenSet> {
    config.validate()?;
    let form = refresh_form(config, client_secret, refresh_token, purpose);
    let response = http.post_form(&config.token_endpoint(), form).await?;
    parse_response(&response)
}

#[cfg(test)]
pub(crate) mod fakes {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use super::*;
    use crate::http::HttpResponse;
    use crate::BoxFuture;

    /// One recorded post: URL and form.
    pub type Post = (String, Vec<(String, String)>);

    /// Answers posts from a queue and records them.
    #[derive(Default)]
    pub struct FakeHttp {
        pub answers: Mutex<VecDeque<Result<HttpResponse>>>,
        pub posts: Mutex<Vec<Post>>,
    }

    impl FakeHttp {
        pub fn answer(&self, status: u16, body: &str) {
            self.answers.lock().unwrap().push_back(Ok(HttpResponse {
                status,
                body: body.as_bytes().to_vec(),
            }));
        }
    }

    impl HttpClient for FakeHttp {
        fn post_form<'a>(
            &'a self,
            url: &'a str,
            form: Vec<(String, String)>,
        ) -> BoxFuture<'a, Result<HttpResponse>> {
            self.posts.lock().unwrap().push((url.to_owned(), form));
            let answer = self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Err(OAuthError::Offline));
            Box::pin(async move { answer })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::fakes::FakeHttp;
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    fn config(provider: Provider) -> ClientConfig {
        ClientConfig {
            provider,
            client_id: "client-1".into(),
            tenant: None,
        }
    }

    fn query(url: &str) -> std::collections::HashMap<String, String> {
        url::Url::parse(url)
            .unwrap()
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect()
    }

    /// Plays the browser: records the URL, then calls the redirect with a
    /// state of the test's choosing.
    struct Browser {
        reply_state: Option<&'static str>,
        seen: Mutex<Option<String>>,
    }

    impl BrowserOpener for Browser {
        fn open(&self, url: &str) -> bool {
            *self.seen.lock().unwrap() = Some(url.to_owned());
            let params = query(url);
            let redirect = url::Url::parse(&params["redirect_uri"]).unwrap();
            let port = redirect.port().unwrap();
            let state = self
                .reply_state
                .map_or_else(|| params["state"].clone(), str::to_owned);
            tokio::spawn(async move {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let request = format!(
                    "GET /?code=auth-code&state={state} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
                );
                stream.write_all(request.as_bytes()).await.unwrap();
                let mut sink = Vec::new();
                let _ = stream.read_to_end(&mut sink).await;
            });
            true
        }
    }

    #[test]
    fn consent_url_carries_pkce_state_and_scopes() {
        let url = authorization_url(
            &config(Provider::Google),
            &[Purpose::Mail],
            "http://127.0.0.1:9/",
            "st",
            "ch",
        )
        .unwrap();
        let q = query(&url);
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["code_challenge"], "ch");
        assert_eq!(q["state"], "st");
        assert_eq!(q["scope"], "https://mail.google.com/ openid email");
        assert_eq!(q["access_type"], "offline");
        assert_eq!(q["redirect_uri"], "http://127.0.0.1:9/");
        let ms = authorization_url(
            &config(Provider::Microsoft),
            &[Purpose::Mail],
            "http://localhost:9/",
            "st",
            "ch",
        )
        .unwrap();
        assert!(ms.contains("/common/oauth2/v2.0/authorize?"));
        assert!(query(&ms)["scope"].contains("offline_access"));
        assert!(authorization_url(
            &ClientConfig {
                client_id: "a b".into(),
                ..config(Provider::Google)
            },
            &[Purpose::Mail],
            "http://127.0.0.1:9/",
            "st",
            "ch"
        )
        .is_err());
    }

    #[tokio::test]
    async fn signs_in_and_exchanges_the_code_with_the_verifier() {
        let http = FakeHttp::default();
        http.answer(
            200,
            r#"{"access_token":"AT","refresh_token":"RT","token_type":"Bearer","expires_in":3600}"#,
        );
        let browser = Browser {
            reply_state: None,
            seen: Mutex::new(None),
        };
        let cfg = config(Provider::Microsoft);
        let grant = sign_in(
            &http,
            &browser,
            SignInRequest {
                config: &cfg,
                client_secret: None,
                purposes: &[Purpose::Mail],
                wait: Duration::from_secs(10),
            },
            &Notify::new(),
        )
        .await
        .unwrap();
        assert_eq!(&*grant.access_token, "AT");
        assert_eq!(&*grant.refresh_token, "RT");
        assert_eq!(format!("{grant:?}"), "Grant { provider: Microsoft, .. }");

        let seen = browser.seen.lock().unwrap().clone().unwrap();
        let consent = query(&seen);
        assert!(consent["redirect_uri"].starts_with("http://localhost:"));
        let posts = http.posts.lock().unwrap();
        let (endpoint, form) = &posts[0];
        assert_eq!(
            endpoint,
            "https://login.microsoftonline.com/common/oauth2/v2.0/token"
        );
        let form: std::collections::HashMap<_, _> = form.iter().cloned().collect();
        assert_eq!(form["grant_type"], "authorization_code");
        assert_eq!(form["code"], "auth-code");
        assert_eq!(form["redirect_uri"], consent["redirect_uri"]);
        assert_eq!(
            pkce::challenge(&form["code_verifier"]),
            consent["code_challenge"]
        );
        assert!(!form.contains_key("client_secret"));
        // Personal Microsoft accounts refuse a redemption without a scope
        // (AADSTS70011): it names the first purpose and the identity scopes.
        assert_eq!(
            form["scope"],
            "https://outlook.office.com/IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send offline_access openid email"
        );
    }

    #[test]
    fn the_exchange_scope_names_one_microsoft_resource_and_none_for_google() {
        let ms = exchange_form(
            &config(Provider::Microsoft),
            None,
            "c",
            "http://localhost:9/",
            "v",
            Purpose::Calendar,
        );
        let ms: std::collections::HashMap<_, _> = ms.into_iter().collect();
        assert_eq!(
            ms["scope"],
            "https://graph.microsoft.com/Calendars.ReadWrite offline_access openid email"
        );
        let google = exchange_form(
            &config(Provider::Google),
            Some("sec"),
            "c",
            "http://127.0.0.1:9/",
            "v",
            Purpose::Mail,
        );
        assert!(!google.iter().any(|(key, _)| key == "scope"));
    }

    #[tokio::test]
    async fn a_forged_state_never_reaches_the_token_endpoint() {
        let http = FakeHttp::default();
        let browser = Browser {
            reply_state: Some("forged"),
            seen: Mutex::new(None),
        };
        let cfg = config(Provider::Google);
        let result = sign_in(
            &http,
            &browser,
            SignInRequest {
                config: &cfg,
                client_secret: Some("GOCSPX-x"),
                purposes: &[Purpose::Mail],
                wait: Duration::from_millis(500),
            },
            &Notify::new(),
        )
        .await;
        assert_eq!(result.unwrap_err(), OAuthError::Timeout);
        assert!(http.posts.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_sign_in_without_a_refresh_token_fails() {
        let http = FakeHttp::default();
        http.answer(200, r#"{"access_token":"AT","token_type":"Bearer"}"#);
        let browser = Browser {
            reply_state: None,
            seen: Mutex::new(None),
        };
        let cfg = config(Provider::Google);
        let result = sign_in(
            &http,
            &browser,
            SignInRequest {
                config: &cfg,
                client_secret: None,
                purposes: &[Purpose::Mail],
                wait: Duration::from_secs(10),
            },
            &Notify::new(),
        )
        .await;
        assert_eq!(result.unwrap_err(), OAuthError::Protocol);
    }

    #[tokio::test]
    async fn refuses_bad_input_before_opening_the_browser() {
        struct Never;
        impl BrowserOpener for Never {
            fn open(&self, _: &str) -> bool {
                panic!("must not open")
            }
        }
        let http = FakeHttp::default();
        let cfg = config(Provider::Google);
        let request = |purposes: &'static [Purpose], secret| SignInRequest {
            config: &cfg,
            client_secret: secret,
            purposes,
            wait: Duration::from_secs(1),
        };
        for bad in [request(&[], None), request(&[Purpose::Mail], Some("a b"))] {
            let result = sign_in(&http, &Never, bad, &Notify::new()).await;
            assert_eq!(result.unwrap_err(), OAuthError::InvalidInput);
        }
    }

    #[tokio::test]
    async fn refresh_posts_a_refresh_grant() {
        let http = FakeHttp::default();
        http.answer(
            200,
            r#"{"access_token":"AT2","token_type":"Bearer","expires_in":1800}"#,
        );
        let cfg = config(Provider::Microsoft);
        let set = refresh(&http, &cfg, None, "RT", Purpose::Mail)
            .await
            .unwrap();
        assert_eq!(&*set.access_token, "AT2");
        assert!(set.refresh_token.is_none());
        let posts = http.posts.lock().unwrap();
        let form: std::collections::HashMap<_, _> = posts[0].1.iter().cloned().collect();
        assert_eq!(form["grant_type"], "refresh_token");
        assert_eq!(form["refresh_token"], "RT");
        assert!(form["scope"].contains("IMAP.AccessAsUser.All"));

        let google = refresh_form(&config(Provider::Google), Some("sec"), "RT", Purpose::Mail);
        let google: std::collections::HashMap<_, _> = google.into_iter().collect();
        assert_eq!(google["client_secret"], "sec");
        assert!(!google.contains_key("scope"));
    }

    #[tokio::test]
    async fn opener_failure_returns_browser_unavailable() {
        struct Closed;
        impl BrowserOpener for Closed {
            fn open(&self, _: &str) -> bool {
                false
            }
        }
        let http = FakeHttp::default();
        let cfg = config(Provider::Google);
        let result = sign_in(
            &http,
            &Closed,
            SignInRequest {
                config: &cfg,
                client_secret: None,
                purposes: &[Purpose::Mail],
                wait: Duration::from_secs(2),
            },
            &Notify::new(),
        )
        .await;
        assert_eq!(result.unwrap_err(), OAuthError::BrowserUnavailable);
    }

    #[tokio::test]
    async fn cancel_aborts_even_during_token_exchange() {
        struct HangingHttp {
            started: std::sync::Arc<Notify>,
        }
        impl HttpClient for HangingHttp {
            fn post_form<'a>(
                &'a self,
                _url: &'a str,
                _form: Vec<(String, String)>,
            ) -> crate::BoxFuture<'a, Result<crate::http::HttpResponse>> {
                self.started.notify_one();
                Box::pin(std::future::pending())
            }
        }
        let started = std::sync::Arc::new(Notify::new());
        let http = HangingHttp {
            started: started.clone(),
        };
        let browser = Browser {
            reply_state: None,
            seen: Mutex::new(None),
        };
        let cancel = std::sync::Arc::new(Notify::new());
        let cancel_trigger = cancel.clone();
        let trigger = tokio::spawn(async move {
            started.notified().await;
            cancel_trigger.notify_waiters();
        });
        let cfg = config(Provider::Google);
        let result = sign_in(
            &http,
            &browser,
            SignInRequest {
                config: &cfg,
                client_secret: None,
                purposes: &[Purpose::Mail],
                wait: Duration::from_secs(5),
            },
            &cancel,
        )
        .await;
        let _ = trigger.await;
        assert_eq!(result.unwrap_err(), OAuthError::Cancelled);
    }

    fn fake_jwt(payload_json: &str) -> String {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","typ":"JWT"}"#);
        let payload = URL_SAFE_NO_PAD.encode(payload_json);
        format!("{header}.{payload}.sig")
    }

    #[tokio::test]
    async fn sign_in_extracts_verified_email_from_id_token() {
        let cfg = config(Provider::Google);
        let jwt = fake_jwt(
            r#"{"iss":"https://accounts.google.com","aud":"client-1","email":"alice@gmail.com","email_verified":true}"#,
        );
        let http = FakeHttp::default();
        http.answer(
            200,
            &format!(
                r#"{{"access_token":"at","refresh_token":"rt","token_type":"Bearer","expires_in":3600,"id_token":"{jwt}"}}"#
            ),
        );
        let browser = Browser {
            reply_state: None,
            seen: Mutex::new(None),
        };
        let cancel = Notify::new();
        let grant = sign_in(
            &http,
            &browser,
            SignInRequest {
                config: &cfg,
                client_secret: None,
                purposes: &[Purpose::Mail],
                wait: Duration::from_secs(5),
            },
            &cancel,
        )
        .await
        .unwrap();
        assert_eq!(grant.account_email.as_deref(), Some("alice@gmail.com"));
        // Debug representation must never include the email address.
        assert!(!format!("{grant:?}").contains("alice@gmail.com"));
    }

    #[test]
    fn extract_id_token_email_handles_microsoft_and_invalid_tokens() {
        let ms = config(Provider::Microsoft);
        let ms_jwt = fake_jwt(
            r#"{"iss":"https://login.microsoftonline.com/common/v2.0","aud":"client-1","preferred_username":"bob@contoso.com"}"#,
        );
        let body = format!(r#"{{"id_token":"{ms_jwt}"}}"#);
        assert_eq!(
            extract_id_token_email(body.as_bytes(), &ms).as_deref(),
            Some("bob@contoso.com")
        );

        let google = config(Provider::Google);
        // Missing id_token -> None
        assert_eq!(extract_id_token_email(br#"{}"#, &google), None);
        // Malformed id_token -> None
        assert_eq!(
            extract_id_token_email(br#"{"id_token":"not-a-jwt"}"#, &google),
            None
        );
        // Oversized id_token -> None
        let huge = format!(r#"{{"id_token":"{}"}}"#, "a".repeat(MAX_ID_TOKEN_BYTES + 1));
        assert_eq!(extract_id_token_email(huge.as_bytes(), &google), None);
        // Wrong aud -> None
        let wrong_aud = fake_jwt(
            r#"{"iss":"https://accounts.google.com","aud":"other","email":"a@gmail.com","email_verified":true}"#,
        );
        assert_eq!(
            extract_id_token_email(
                format!(r#"{{"id_token":"{wrong_aud}"}}"#).as_bytes(),
                &google
            ),
            None
        );
        // Unverified Google email -> None
        let unverified = fake_jwt(
            r#"{"iss":"https://accounts.google.com","aud":"client-1","email":"a@gmail.com","email_verified":false}"#,
        );
        assert_eq!(
            extract_id_token_email(
                format!(r#"{{"id_token":"{unverified}"}}"#).as_bytes(),
                &google
            ),
            None
        );
    }

    /// Signs in through the fake server. The token answer names `scope` when
    /// given and leaves the scope field out otherwise.
    async fn sign_in_answering_scope(
        provider: Provider,
        purposes: &[Purpose],
        scope: Option<&str>,
    ) -> Result<Grant> {
        let http = FakeHttp::default();
        let scope_field = scope.map_or_else(String::new, |text| format!(r#","scope":"{text}""#));
        http.answer(
            200,
            &format!(
                r#"{{"access_token":"at","refresh_token":"rt","token_type":"Bearer","expires_in":3600{scope_field}}}"#
            ),
        );
        let browser = Browser {
            reply_state: None,
            seen: Mutex::new(None),
        };
        let cfg = config(provider);
        sign_in(
            &http,
            &browser,
            SignInRequest {
                config: &cfg,
                client_secret: None,
                purposes,
                wait: Duration::from_secs(10),
            },
            &Notify::new(),
        )
        .await
    }

    const GOOGLE_MAIL: &str = "https://mail.google.com/";
    const GOOGLE_CALENDAR: &str = "https://www.googleapis.com/auth/calendar";

    #[tokio::test]
    async fn google_sign_in_with_every_requested_scope_is_accepted() {
        let scope = format!("{GOOGLE_MAIL} {GOOGLE_CALENDAR} openid email");
        let grant = sign_in_answering_scope(
            Provider::Google,
            &[Purpose::Mail, Purpose::Calendar],
            Some(&scope),
        )
        .await
        .unwrap();
        assert_eq!(grant.purposes, vec![Purpose::Mail, Purpose::Calendar]);
    }

    #[tokio::test]
    async fn google_sign_in_without_the_calendar_scope_is_refused() {
        let scope = format!("{GOOGLE_MAIL} openid email");
        let result = sign_in_answering_scope(
            Provider::Google,
            &[Purpose::Mail, Purpose::Calendar],
            Some(&scope),
        )
        .await;
        assert_eq!(result.unwrap_err(), OAuthError::MissingPermission);
    }

    #[tokio::test]
    async fn google_sign_in_without_the_mail_scope_is_refused() {
        let scope = format!("{GOOGLE_CALENDAR} openid email");
        let result = sign_in_answering_scope(
            Provider::Google,
            &[Purpose::Mail, Purpose::Calendar],
            Some(&scope),
        )
        .await;
        assert_eq!(result.unwrap_err(), OAuthError::MissingPermission);
        let mail_only =
            sign_in_answering_scope(Provider::Google, &[Purpose::Mail], Some("openid email")).await;
        assert_eq!(mail_only.unwrap_err(), OAuthError::MissingPermission);
    }

    #[tokio::test]
    async fn google_answer_without_a_scope_field_is_accepted() {
        let result =
            sign_in_answering_scope(Provider::Google, &[Purpose::Mail, Purpose::Calendar], None)
                .await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn google_scope_order_and_unknown_extra_scopes_do_not_matter() {
        let scope = format!(
            "https://www.googleapis.com/auth/drive {GOOGLE_CALENDAR} openid email {GOOGLE_MAIL}"
        );
        let result = sign_in_answering_scope(
            Provider::Google,
            &[Purpose::Calendar, Purpose::Mail],
            Some(&scope),
        )
        .await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn microsoft_answer_with_fewer_scopes_is_accepted() {
        let result = sign_in_answering_scope(
            Provider::Microsoft,
            &[Purpose::Mail, Purpose::Calendar],
            Some("offline_access openid"),
        )
        .await;
        assert!(result.is_ok());
    }
}
