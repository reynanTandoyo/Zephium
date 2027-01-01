//! Fork-owned (T-0034, prepares T-0040): OAuth sign-in commands.
//!
//! The frame sends a client ID the person typed (never committed) and gets
//! back an opaque, single-use grant handle. The tokens stay here: the
//! refresh token goes to the OS vault when the handle is consumed by
//! `mail_add_account` (or `mail_update_account`), the access token stays in
//! memory. Nothing secret is returned, logged or stored in the database.
use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use zephium_oauth::flow::{self, BrowserOpener, Grant, SignInRequest, DEFAULT_WAIT};
use zephium_oauth::http::{HttpClient, HttpResponse, MAX_BODY_BYTES};
use zephium_oauth::manager::TokenManager;
use zephium_oauth::pkce;
use zephium_oauth::provider::{ClientConfig, Provider, Purpose};
use zephium_oauth::vault::OsRefreshVault;
use zephium_oauth::{BoxFuture, OAuthError};
use zeroize::Zeroizing;

/// Grants waiting to be attached to an account.
const MAX_GRANTS: usize = 4;
/// How long an unused grant stays valid.
const GRANT_TTL: Duration = Duration::from_secs(10 * 60);
const TOKEN_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// Distinct purposes one sign-in may ask for (mail and calendar).
const MAX_PURPOSES: usize = 2;

// ---------------------------------------------------------------------------
// Wire types
// ---------------------------------------------------------------------------

/// Why an OAuth command failed. A closed set: no server or browser text.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OAuthErrorV1 {
    InvalidInput,
    Cancelled,
    Timeout,
    Offline,
    Denied,
    MissingPermission,
    StateMismatch,
    Protocol,
    Rejected,
    SignInRequired,
    Credentials,
    Busy,
    Unsupported,
    BrowserUnavailable,
    Internal,
}

impl OAuthErrorV1 {
    pub(crate) fn category(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::Cancelled => "cancelled",
            Self::Timeout => "timeout",
            Self::Offline => "offline",
            Self::Denied => "denied",
            Self::MissingPermission => "missing_permission",
            Self::StateMismatch => "state_mismatch",
            Self::Protocol => "protocol",
            Self::Rejected => "rejected",
            Self::SignInRequired => "sign_in_required",
            Self::Credentials => "credentials",
            Self::Busy => "busy",
            Self::Unsupported => "unsupported",
            Self::BrowserUnavailable => "browser_unavailable",
            Self::Internal => "internal",
        }
    }
}

impl From<OAuthError> for OAuthErrorV1 {
    fn from(error: OAuthError) -> Self {
        match error {
            OAuthError::InvalidInput => Self::InvalidInput,
            OAuthError::Cancelled => Self::Cancelled,
            OAuthError::Timeout => Self::Timeout,
            OAuthError::Offline => Self::Offline,
            OAuthError::Denied => Self::Denied,
            OAuthError::MissingPermission => Self::MissingPermission,
            OAuthError::StateMismatch => Self::StateMismatch,
            OAuthError::Protocol => Self::Protocol,
            OAuthError::Rejected => Self::Rejected,
            OAuthError::SignInRequired => Self::SignInRequired,
            OAuthError::Credentials => Self::Credentials,
            OAuthError::Busy => Self::Busy,
            OAuthError::Unsupported => Self::Unsupported,
            OAuthError::BrowserUnavailable => Self::BrowserUnavailable,
            OAuthError::Internal => Self::Internal,
        }
    }
}

type Reply<T> = Result<T, OAuthErrorV1>;

/// The identity provider.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OAuthProviderV1 {
    Microsoft,
    Google,
}

impl From<OAuthProviderV1> for Provider {
    fn from(provider: OAuthProviderV1) -> Self {
        match provider {
            OAuthProviderV1::Microsoft => Self::Microsoft,
            OAuthProviderV1::Google => Self::Google,
        }
    }
}

impl From<Provider> for OAuthProviderV1 {
    fn from(provider: Provider) -> Self {
        match provider {
            Provider::Microsoft => Self::Microsoft,
            Provider::Google => Self::Google,
        }
    }
}

/// What a sign-in asks permission for.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OAuthPurposeV1 {
    Mail,
    Calendar,
}

impl From<OAuthPurposeV1> for Purpose {
    fn from(purpose: OAuthPurposeV1) -> Self {
        match purpose {
            OAuthPurposeV1::Mail => Self::Mail,
            OAuthPurposeV1::Calendar => Self::Calendar,
        }
    }
}

/// The purposes a sign-in asks for: none or an empty list means mail only
/// (the behaviour before purposes existed); repeats are dropped.
fn purposes_of(requested: Option<Vec<OAuthPurposeV1>>) -> Result<Vec<Purpose>, OAuthError> {
    let mut purposes: Vec<Purpose> = Vec::with_capacity(MAX_PURPOSES);
    for purpose in requested.unwrap_or_default() {
        let purpose = Purpose::from(purpose);
        if !purposes.contains(&purpose) {
            purposes.push(purpose);
        }
    }
    if purposes.len() > MAX_PURPOSES {
        return Err(OAuthError::InvalidInput);
    }
    if purposes.is_empty() {
        purposes.push(Purpose::Mail);
    }
    Ok(purposes)
}

/// The result of a completed sign-in. The handle is opaque and single-use:
/// pass it as `oauth_grant` to `mail_add_account` (or `mail_update_account`)
/// within ten minutes. No token is in here.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct OAuthGrantV1 {
    pub(crate) handle: String,
    pub(crate) provider: OAuthProviderV1,
    pub(crate) client_id: String,
    pub(crate) tenant: Option<String>,
    /// Seconds until the handle expires.
    pub(crate) expires_in_secs: u32,
    /// The signed-in email address from the provider's `id_token`, if present.
    /// Memory only; never logged or stored in the vault.
    pub(crate) account_email: Option<String>,
}

// ---------------------------------------------------------------------------
// Runtime
// ---------------------------------------------------------------------------

/// Posts token requests with `reqwest`: HTTPS only, no redirects, bounded
/// time and size.
struct ReqwestHttp(Option<reqwest::Client>);

impl ReqwestHttp {
    fn new() -> Self {
        Self(
            reqwest::Client::builder()
                .timeout(TOKEN_REQUEST_TIMEOUT)
                .user_agent("Zephium")
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .ok(),
        )
    }
}

impl HttpClient for ReqwestHttp {
    fn post_form<'a>(
        &'a self,
        url: &'a str,
        form: Vec<(String, String)>,
    ) -> BoxFuture<'a, Result<HttpResponse, OAuthError>> {
        Box::pin(async move {
            let client = self.0.as_ref().ok_or(OAuthError::Internal)?;
            if !url.starts_with("https://") {
                return Err(OAuthError::InvalidInput);
            }
            let body = zephium_oauth::http::encode_form(&form);
            let mut response = client
                .post(url)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(body.to_string())
                .send()
                .await
                .map_err(|error| {
                    // T-971: "offline" alone does not say whether the request
                    // never left or the provider failed; name the stage.
                    let stage = if error.is_timeout() {
                        "timeout"
                    } else if error.is_connect() {
                        "connect"
                    } else if error.is_request() {
                        "request"
                    } else {
                        "other"
                    };
                    let cause = innermost_cause(&error);
                    write_diagnostic(format_args!(
                        "oauth: token_post failed stage={stage} cause={cause}"
                    ));
                    if error.is_timeout() {
                        OAuthError::Timeout
                    } else {
                        OAuthError::Offline
                    }
                })?;
            let status = response.status().as_u16();
            if status == 429 || status >= 500 {
                write_diagnostic(format_args!("oauth: token_post provider_status={status}"));
            }
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| {
                write_diagnostic(format_args!("oauth: token_post failed stage=body"));
                OAuthError::Offline
            })? {
                if body.len() + chunk.len() > MAX_BODY_BYTES {
                    return Err(OAuthError::Protocol);
                }
                body.extend_from_slice(&chunk);
            }
            Ok(HttpResponse { status, body })
        })
    }
}

/// The deepest source of a failed token request, for the diagnostic log
/// (T-971): an I/O kind, or the lowest layer's own words (TLS, DNS, TCP).
/// reqwest's own message names the URL, so only causes below it are read,
/// and any that mention a scheme or a host are left out.
fn innermost_cause(error: &reqwest::Error) -> String {
    use std::error::Error as _;
    let mut cause = String::from("none");
    let mut source = error.source();
    while let Some(current) = source {
        let text = match current.downcast_ref::<std::io::Error>() {
            Some(io) if io.get_ref().is_none() => format!("io:{:?}", io.kind()),
            _ => current.to_string(),
        };
        if !text.contains("://") && !text.contains("login.") && !text.contains(".com") {
            cause = text.chars().take(160).collect();
        }
        source = current.source();
    }
    cause.replace(['\r', '\n'], " ")
}

/// Opens the consent page in the system's default browser, or falls back to a
/// Zephium tab when Zephium itself is the default browser or no other browser
/// can open the link (T-243, T-246).
struct ConsentOpener {
    app: tauri::AppHandle,
    prefer_zephium_tab: bool,
}

fn consent_url_ok(url: &str) -> bool {
    url.starts_with("https://") && !url.contains(['\0', '\r', '\n'])
}

impl BrowserOpener for ConsentOpener {
    fn open(&self, url: &str) -> bool {
        // Only the HTTPS consent page the oauth crate built is ever opened.
        if !consent_url_ok(url) {
            return false;
        }
        if !self.prefer_zephium_tab && open_in_system_browser(url) {
            write_diagnostic(format_args!("oauth: step=open_browser via=system ok=true"));
            return true;
        }
        let via = if self.prefer_zephium_tab {
            "zephium_tab_default"
        } else {
            "zephium_tab_fallback"
        };
        let ok = open_in_zephium_tab(&self.app, url);
        write_diagnostic(format_args!("oauth: step=open_browser via={via} ok={ok}"));
        ok
    }
}

fn open_in_zephium_tab(app: &tauri::AppHandle, url: &str) -> bool {
    if !consent_url_ok(url) || !zephium_core::navigation::is_allowed_str(url) {
        return false;
    }
    let Some(shell) = app.try_state::<Handle>() else {
        return false;
    };
    let dispatched = shell.dispatch(Command::OpenExternal(vec![url.to_owned()]));
    if dispatched {
        if let Some(window) = app.get_webview_window(MAIN_LABEL) {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }
    dispatched
}

#[cfg(target_os = "windows")]
fn open_in_system_browser(url: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
    // ShellExecuteW requires STA COM on the calling thread and may block on
    // shell extensions; run it on a short-lived dedicated thread so the Tokio
    // worker is never blocked and COM is always initialized properly.
    std::thread::spawn(move || {
        // SAFETY: STA COM initialization paired with CoUninitialize on this
        // thread when it succeeds, followed by a NUL-terminated https URL for
        // the plain "open" verb. ShellExecute reports success as > 32.
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let result = ShellExecuteW(
                None,
                windows::core::w!("open"),
                PCWSTR(wide.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            );
            if com.is_ok() {
                CoUninitialize();
            }
            result.0 as isize > 32
        }
    })
    .join()
    .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn open_in_system_browser(url: &str) -> bool {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};
    NSURL::URLWithString(&NSString::from_str(url))
        .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn open_in_system_browser(_url: &str) -> bool {
    false
}

/// The process-wide token manager: refresh tokens in the OS vault, access
/// tokens in memory. The mail engine uses it through `AccessTokenSource`.
pub(crate) fn token_manager() -> Arc<TokenManager> {
    static MANAGER: OnceLock<Arc<TokenManager>> = OnceLock::new();
    MANAGER
        .get_or_init(|| {
            Arc::new(TokenManager::new(
                Arc::new(ReqwestHttp::new()),
                Arc::new(OsRefreshVault),
            ))
        })
        .clone()
}

struct Pending {
    grant: Grant,
    created: Instant,
    /// Purposes of the grant no account has taken yet. One sign-in can
    /// create a mail account and a calendar account (T-234): each takes the
    /// grant once for its own purpose, and the handle is gone when the last
    /// purpose is taken.
    remaining: Vec<Purpose>,
}

fn grants() -> &'static Mutex<HashMap<String, Pending>> {
    static GRANTS: OnceLock<Mutex<HashMap<String, Pending>>> = OnceLock::new();
    GRANTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_grants() -> std::sync::MutexGuard<'static, HashMap<String, Pending>> {
    grants().lock().unwrap_or_else(|e| e.into_inner())
}

fn purge(map: &mut HashMap<String, Pending>) {
    map.retain(|_, pending| pending.created.elapsed() < GRANT_TTL);
}

fn keep_grant(grant: Grant) -> Result<String, OAuthError> {
    let handle = pkce::handle(18)?;
    let mut map = lock_grants();
    purge(&mut map);
    if map.len() >= MAX_GRANTS {
        let oldest = map
            .iter()
            .min_by_key(|(_, pending)| pending.created)
            .map(|(key, _)| key.clone());
        if let Some(oldest) = oldest {
            map.remove(&oldest);
        }
    }
    let remaining = grant.purposes.clone();
    map.insert(
        handle.clone(),
        Pending {
            grant,
            created: Instant::now(),
            remaining,
        },
    );
    Ok(handle)
}

/// Drops a grant handle whatever is left of it.
pub(crate) fn take_grant(handle: &str) -> Option<Grant> {
    let mut map = lock_grants();
    purge(&mut map);
    map.remove(handle).map(|pending| pending.grant)
}

/// The grant for one purpose. A handle works once per purpose it was asked
/// for: an account takes it for mail, another for calendar, and a second take
/// for the same purpose, or a purpose the sign-in did not ask for, finds
/// nothing (and consumes nothing).
///
/// The copy handed out names only that purpose. Its access token is kept only
/// when it was issued for that purpose (the sign-in's first one): Microsoft
/// issues a token per resource, so for any other purpose the copy carries an
/// already-expired token and the first request refreshes with the right scope.
pub(crate) fn take_grant_for(handle: &str, purpose: Purpose) -> Option<Grant> {
    let mut map = lock_grants();
    purge(&mut map);
    let pending = map.get_mut(handle)?;
    let at = pending.remaining.iter().position(|left| *left == purpose)?;
    pending.remaining.remove(at);
    let grant = copy_for(&pending.grant, purpose);
    if pending.remaining.is_empty() {
        map.remove(handle);
    }
    Some(grant)
}

fn copy_for(grant: &Grant, purpose: Purpose) -> Grant {
    let issued_for = grant.purposes.first() == Some(&purpose);
    Grant {
        config: grant.config.clone(),
        client_secret: grant.client_secret.clone(),
        access_token: grant.access_token.clone(),
        refresh_token: grant.refresh_token.clone(),
        lifetime: if issued_for {
            grant.lifetime
        } else {
            Duration::ZERO
        },
        purposes: vec![purpose],
        account_email: grant.account_email.clone(),
    }
}

/// Who a sign-in handle stands for, while `purpose` is still untaken.
pub(crate) fn grant_config(handle: &str, purpose: Purpose) -> Option<ClientConfig> {
    let mut map = lock_grants();
    purge(&mut map);
    let pending = map.get(handle)?;
    pending
        .remaining
        .contains(&purpose)
        .then(|| pending.grant.config.clone())
}

/// Who signed in, for a handle that `purpose` has not taken yet: the provider
/// and the address the provider named (`None` when it named none). Nothing is
/// consumed. Used to refuse another person's sign-in for an account that
/// exists (T-779).
pub(crate) fn grant_identity(handle: &str, purpose: Purpose) -> Option<(Provider, Option<String>)> {
    let mut map = lock_grants();
    purge(&mut map);
    let pending = map.get(handle)?;
    pending.remaining.contains(&purpose).then(|| {
        (
            pending.grant.config.provider,
            pending.grant.account_email.clone(),
        )
    })
}

/// The sign-in's configuration and a copy of its access token, without
/// consuming the handle (used to test an account before it is saved). The
/// token serves `purpose` only when the sign-in's first purpose was that one
/// and nothing has taken it yet.
pub(crate) fn peek_grant(
    handle: &str,
    purpose: Purpose,
) -> Option<(ClientConfig, Zeroizing<String>)> {
    let mut map = lock_grants();
    purge(&mut map);
    let pending = map.get(handle)?;
    (pending.grant.purposes.first() == Some(&purpose)
        && pending.remaining.contains(&purpose)
        && pending.created.elapsed() + Duration::from_secs(60) < pending.grant.lifetime)
        .then(|| {
            (
                pending.grant.config.clone(),
                pending.grant.access_token.clone(),
            )
        })
}

struct WaitingSlot {
    id: u64,
    cancel: Arc<Notify>,
}

fn waiting() -> &'static Mutex<Option<WaitingSlot>> {
    static WAITING: OnceLock<Mutex<Option<WaitingSlot>>> = OnceLock::new();
    WAITING.get_or_init(|| Mutex::new(None))
}

fn next_waiting_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Clears the waiting slot when a sign-in finishes, fails, times out, or is
/// dropped (T-244). Only removes its own `id`, so a late drop after a cancel
/// never disturbs a newer sign-in.
struct WaitingGuard(u64);

impl Drop for WaitingGuard {
    fn drop(&mut self) {
        let mut slot = waiting().lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|current| current.id == self.0) {
            *slot = None;
        }
    }
}

fn acquire_waiting() -> Result<(WaitingGuard, Arc<Notify>), OAuthError> {
    let mut slot = waiting().lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return Err(OAuthError::Busy);
    }
    let id = next_waiting_id();
    let cancel = Arc::new(Notify::new());
    *slot = Some(WaitingSlot {
        id,
        cancel: cancel.clone(),
    });
    Ok((WaitingGuard(id), cancel))
}

fn cancel_waiting() -> bool {
    let slot = waiting().lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(slot) = slot {
        slot.cancel.notify_waiters();
        true
    } else {
        false
    }
}

fn log(command: &str, ok: bool) {
    // Codes only: never a client ID, address, token or URL.
    write_diagnostic(format_args!("oauth: command={command} ok={ok}"));
}

fn format_outcome_diagnostic(
    command: &str,
    error: Option<OAuthErrorV1>,
    detail: Option<zephium_oauth::ProviderErrorDetail>,
) -> String {
    match error {
        None => format!("oauth: command={command} ok=true"),
        Some(error) => {
            let category = error.category();
            if matches!(error, OAuthErrorV1::Rejected | OAuthErrorV1::SignInRequired) {
                if let Some(detail) = detail {
                    let keyword = detail.keyword.as_str();
                    let codes = detail.codes();
                    if codes.is_empty() {
                        return format!(
                            "oauth: command={command} ok=false category={category} provider_error={keyword}"
                        );
                    }
                    let joined = codes
                        .iter()
                        .map(u64::to_string)
                        .collect::<Vec<_>>()
                        .join(",");
                    return format!(
                        "oauth: command={command} ok=false category={category} provider_error={keyword} codes={joined}"
                    );
                }
            }
            format!("oauth: command={command} ok=false category={category}")
        }
    }
}

fn log_outcome(command: &str, error: Option<OAuthErrorV1>) {
    // Failure category + allow-listed provider keyword/numeric codes only:
    // never error_description, client ID, address, token or URL (T-245, T-962).
    let detail = zephium_oauth::take_last_provider_error();
    let line = format_outcome_diagnostic(command, error, detail);
    write_diagnostic(format_args!("{line}"));
}

fn gate(caller: &WebviewWindow, command: &'static str) -> Reply<()> {
    if !authorize(caller, CallerPolicy::Main, command) || shutdown_started(caller.app_handle()) {
        return Err(OAuthErrorV1::Internal);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// Opens the system browser at the provider's consent page and waits (up to
/// three minutes) for the person to finish. One sign-in at a time. The
/// `client_id` is the one the person registered; `client_secret` is only for
/// Google "Desktop app" clients, which Google also issues a secret for.
/// `purposes` says what the grant may be used for: `None` or empty means mail.
#[tauri::command]
#[specta::specta]
pub(crate) async fn oauth_sign_in(
    caller: WebviewWindow,
    provider: OAuthProviderV1,
    client_id: String,
    tenant: Option<String>,
    client_secret: Option<String>,
    purposes: Option<Vec<OAuthPurposeV1>>,
) -> Reply<OAuthGrantV1> {
    gate(&caller, "oauth_sign_in")?;
    let client_secret = client_secret
        .filter(|secret| !secret.trim().is_empty())
        .map(Zeroizing::new);
    let outcome = run_sign_in(
        &caller,
        provider,
        &client_id,
        tenant,
        client_secret,
        purposes,
    )
    .await;
    log_outcome("sign_in", outcome.as_ref().err().copied());
    outcome
}

/// Signs an account that exists already in again (T-779), for example after
/// its refresh token expired or was revoked: the same consent page as
/// [`oauth_sign_in`], with the client the account was added with. The frame
/// names the account and its client; a Google "Desktop app" client's secret
/// comes from the account's vault entry, so the person never types it again
/// and it never crosses IPC. The returned handle goes to
/// `mail_update_account` (`oauth_grant`) and `calendar_sign_in_again`, which
/// check that it belongs to the same provider and address.
#[tauri::command]
#[specta::specta]
pub(crate) async fn oauth_sign_in_again(
    caller: WebviewWindow,
    account: String,
    provider: OAuthProviderV1,
    client_id: String,
    tenant: Option<String>,
    purposes: Option<Vec<OAuthPurposeV1>>,
) -> Reply<OAuthGrantV1> {
    gate(&caller, "oauth_sign_in_again")?;
    if !again_input_ok(&account, &client_id) {
        log_outcome("sign_in_again", Some(OAuthErrorV1::InvalidInput));
        return Err(OAuthErrorV1::InvalidInput);
    }
    let stored = stored_client_secret(&account).await;
    let client_secret = crate::oauth_builtin::again_secret(
        crate::oauth_builtin::built_in(provider),
        &client_id,
        stored,
    );
    let outcome = run_sign_in(
        &caller,
        provider,
        &client_id,
        tenant,
        client_secret,
        purposes,
    )
    .await;
    log_outcome("sign_in_again", outcome.as_ref().err().copied());
    outcome
}

/// An account id the vault accepts and the client the account was added
/// with: a sign-in again never falls back to another client.
fn again_input_ok(account: &str, client_id: &str) -> bool {
    zephium_oauth::vault::id_ok(account) && zephium_oauth::provider::client_id_ok(client_id.trim())
}

/// The client secret stored with an account's refresh token, if any. A
/// missing or unreadable entry means no secret: a client that needs one is
/// then refused by the provider, and the sign-in reports that.
async fn stored_client_secret(account: &str) -> Option<Zeroizing<String>> {
    use zephium_oauth::vault::RefreshVault;
    let account = account.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let mut stored = OsRefreshVault.get(&account).ok()?;
        stored.client_secret.take().map(Zeroizing::new)
    })
    .await
    .ok()
    .flatten()
}

/// The shared part of both sign-in commands: picks the client, opens the
/// consent page and keeps the finished grant behind a handle.
async fn run_sign_in(
    caller: &WebviewWindow,
    provider: OAuthProviderV1,
    client_id: &str,
    tenant: Option<String>,
    client_secret: Option<Zeroizing<String>>,
    purposes: Option<Vec<OAuthPurposeV1>>,
) -> Reply<OAuthGrantV1> {
    // T-233: a blank Google client ID means the built-in client, if any.
    let (client_id, client_secret) = crate::oauth_builtin::resolve(
        crate::oauth_builtin::built_in(provider),
        client_id,
        client_secret,
    );
    let prefer_zephium_tab =
        tauri::async_runtime::spawn_blocking(crate::default_browser::is_default_blocking)
            .await
            .unwrap_or(false);
    let opener = ConsentOpener {
        app: caller.app_handle().clone(),
        prefer_zephium_tab,
    };
    let outcome = match purposes_of(purposes) {
        Ok(purposes) => {
            sign_in(
                &opener,
                provider,
                client_id,
                tenant,
                client_secret.as_ref().map(|secret| secret.as_str()),
                &purposes,
            )
            .await
        }
        Err(error) => Err(error),
    };
    outcome.map_err(Into::into)
}

async fn sign_in(
    opener: &dyn BrowserOpener,
    provider: OAuthProviderV1,
    client_id: String,
    tenant: Option<String>,
    client_secret: Option<&str>,
    purposes: &[Purpose],
) -> Result<OAuthGrantV1, OAuthError> {
    let tenant = tenant
        .map(|tenant| tenant.trim().to_owned())
        .filter(|tenant| !tenant.is_empty());
    let config = ClientConfig {
        provider: provider.into(),
        client_id: client_id.trim().to_owned(),
        tenant: (Provider::from(provider) == Provider::Microsoft)
            .then_some(tenant)
            .flatten(),
    };
    let (_guard, cancel) = acquire_waiting()?;
    let http = ReqwestHttp::new();
    let grant = flow::sign_in(
        &http,
        opener,
        SignInRequest {
            config: &config,
            client_secret,
            purposes,
            wait: DEFAULT_WAIT,
        },
        &cancel,
    )
    .await?;
    let expires = u32::try_from(GRANT_TTL.as_secs()).unwrap_or(u32::MAX);
    let account_email = grant.account_email.clone();
    let handle = keep_grant(grant)?;
    Ok(OAuthGrantV1 {
        handle,
        provider,
        client_id: config.client_id,
        tenant: config.tenant,
        expires_in_secs: expires,
        account_email,
    })
}

/// Stops a sign-in that is waiting for the browser (the person gave up).
#[tauri::command]
#[specta::specta]
pub(crate) fn oauth_cancel_sign_in(caller: WebviewWindow) -> Reply<()> {
    gate(&caller, "oauth_cancel_sign_in")?;
    let cancelled = cancel_waiting();
    write_diagnostic(format_args!(
        "oauth: command=cancel_sign_in active={cancelled}"
    ));
    Ok(())
}

/// Throws away a grant that was not attached to an account.
#[tauri::command]
#[specta::specta]
pub(crate) fn oauth_discard_grant(caller: WebviewWindow, handle: String) -> Reply<()> {
    gate(&caller, "oauth_discard_grant")?;
    drop(take_grant(&handle));
    log("discard_grant", true);
    Ok(())
}

/// Forgets an account's tokens: removes its refresh token from the OS vault
/// and drops the access token. The mail account stays and asks for a new
/// sign-in; the grant itself is revoked in the person's Microsoft or Google
/// account settings.
#[tauri::command]
#[specta::specta]
pub(crate) async fn oauth_sign_out(caller: WebviewWindow, account: String) -> Reply<()> {
    gate(&caller, "oauth_sign_out")?;
    let outcome = token_manager().sign_out(&account).await;
    log("sign_out", outcome.is_ok());
    outcome.map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests of one program share the few places for kept sign-ins, and one of
    /// them fills all of them. Each test that keeps one takes its turn.
    fn grants_turn() -> std::sync::MutexGuard<'static, ()> {
        static TURN: Mutex<()> = Mutex::new(());
        TURN.lock().unwrap_or_else(|broken| broken.into_inner())
    }

    #[test]
    fn a_refused_token_request_names_its_cause_without_the_address() {
        // A closed local port: the request never leaves (T-971).
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let error = tauri::async_runtime::block_on(async move {
            reqwest::Client::new()
                .post(format!("http://127.0.0.1:{port}/token"))
                .send()
                .await
                .unwrap_err()
        });
        assert!(error.is_connect());
        let cause = innermost_cause(&error);
        assert_ne!(cause, "none");
        assert!(!cause.contains("127.0.0.1"), "{cause}");
        assert!(!cause.contains("/token"), "{cause}");
    }

    fn grant(lifetime: u64) -> Grant {
        grant_for(lifetime, vec![Purpose::Mail])
    }

    fn grant_for(lifetime: u64, purposes: Vec<Purpose>) -> Grant {
        Grant {
            config: ClientConfig {
                provider: Provider::Google,
                client_id: "id".into(),
                tenant: None,
            },
            client_secret: None,
            access_token: Zeroizing::new("AT".into()),
            refresh_token: Zeroizing::new("RT".into()),
            lifetime: Duration::from_secs(lifetime),
            purposes,
            account_email: None,
        }
    }

    #[test]
    fn a_grants_identity_is_read_without_taking_it() {
        let _turn = grants_turn();
        let mut signed_in = grant_for(3600, vec![Purpose::Mail, Purpose::Calendar]);
        signed_in.account_email = Some("me@example.com".into());
        let handle = keep_grant(signed_in).unwrap();
        let identity = grant_identity(&handle, Purpose::Calendar);
        assert_eq!(
            identity,
            Some((Provider::Google, Some("me@example.com".to_owned())))
        );
        // Reading twice consumes nothing; taking for mail leaves calendar.
        assert!(grant_identity(&handle, Purpose::Mail).is_some());
        assert!(take_grant_for(&handle, Purpose::Mail).is_some());
        assert!(grant_identity(&handle, Purpose::Mail).is_none());
        assert!(grant_identity(&handle, Purpose::Calendar).is_some());
        assert!(grant_identity("not-a-handle", Purpose::Mail).is_none());
        drop(take_grant(&handle));
    }

    #[test]
    fn signing_in_again_needs_a_vault_id_and_the_accounts_client() {
        assert!(again_input_ok(
            "01HZX-account",
            "123-abc.apps.googleusercontent.com"
        ));
        assert!(again_input_ok("a1", "67f44f39-c00c-4204-945f-9dd078ce128e"));
        // A blank client would fall back to the built-in one: refused.
        assert!(!again_input_ok("a1", ""));
        assert!(!again_input_ok("a1", "   "));
        assert!(!again_input_ok("", "client"));
        assert!(!again_input_ok("../a1", "client"));
        assert!(!again_input_ok(&"a".repeat(41), "client"));
        assert!(!again_input_ok("a1", "has space"));
    }

    #[test]
    fn grant_handles_are_single_use_and_bounded() {
        let _turn = grants_turn();
        let handle = keep_grant(grant(3600)).unwrap();
        assert!(peek_grant(&handle, Purpose::Mail).is_some());
        assert!(take_grant(&handle).is_some());
        assert!(take_grant(&handle).is_none());
        assert!(take_grant("not-a-handle").is_none());
        let handles: Vec<_> = (0..MAX_GRANTS + 2)
            .map(|_| keep_grant(grant(3600)).unwrap())
            .collect();
        assert!(lock_grants().len() <= MAX_GRANTS);
        assert!(take_grant(&handles[0]).is_none());
        for handle in &handles {
            drop(take_grant(handle));
        }
    }

    #[test]
    fn one_sign_in_serves_a_mail_and_a_calendar_account_once_each() {
        let _turn = grants_turn();
        let handle = keep_grant(grant_for(3600, vec![Purpose::Mail, Purpose::Calendar])).unwrap();
        // Mail first: its token was issued for mail and is kept.
        let mail = take_grant_for(&handle, Purpose::Mail).unwrap();
        assert_eq!(mail.purposes, vec![Purpose::Mail]);
        assert_eq!(mail.lifetime, Duration::from_secs(3600));
        assert_eq!(&*mail.refresh_token, "RT");
        // The mail purpose is spent; the handle still serves calendar.
        assert!(take_grant_for(&handle, Purpose::Mail).is_none());
        assert!(grant_config(&handle, Purpose::Mail).is_none());
        assert!(grant_config(&handle, Purpose::Calendar).is_some());
        // The calendar copy does not claim the mail token: it is already
        // expired, so the first Graph request refreshes with calendar scopes.
        let calendar = take_grant_for(&handle, Purpose::Calendar).unwrap();
        assert_eq!(calendar.purposes, vec![Purpose::Calendar]);
        assert_eq!(calendar.lifetime, Duration::ZERO);
        assert_eq!(&*calendar.refresh_token, "RT");
        // Both taken: the handle is gone.
        assert!(take_grant_for(&handle, Purpose::Calendar).is_none());
        assert!(take_grant(&handle).is_none());
    }

    #[test]
    fn a_purpose_the_sign_in_did_not_ask_for_takes_nothing() {
        let _turn = grants_turn();
        let handle = keep_grant(grant(3600)).unwrap();
        assert!(take_grant_for(&handle, Purpose::Calendar).is_none());
        assert!(grant_config(&handle, Purpose::Calendar).is_none());
        // The refusal consumed nothing.
        assert!(take_grant_for(&handle, Purpose::Mail).is_some());
        assert!(take_grant_for("not-a-handle", Purpose::Mail).is_none());
    }

    #[test]
    fn calendar_can_go_first_and_the_second_take_gets_an_expired_token() {
        let _turn = grants_turn();
        let handle = keep_grant(grant_for(3600, vec![Purpose::Calendar, Purpose::Mail])).unwrap();
        // The access token belongs to calendar, so it cannot test a mail login.
        assert!(peek_grant(&handle, Purpose::Mail).is_none());
        assert!(peek_grant(&handle, Purpose::Calendar).is_some());
        let mail = take_grant_for(&handle, Purpose::Mail).unwrap();
        assert_eq!(mail.lifetime, Duration::ZERO);
        let calendar = take_grant_for(&handle, Purpose::Calendar).unwrap();
        assert_eq!(calendar.lifetime, Duration::from_secs(3600));
        assert!(take_grant(&handle).is_none());
    }

    #[test]
    fn an_expiring_access_token_is_not_offered_for_testing() {
        let _turn = grants_turn();
        let handle = keep_grant(grant(30)).unwrap();
        assert!(peek_grant(&handle, Purpose::Mail).is_none());
        drop(take_grant(&handle));
    }

    #[test]
    fn the_browser_opener_refuses_non_https_urls() {
        assert!(!consent_url_ok("http://example.com/"));
        assert!(!consent_url_ok("file:///c:/windows/system32/calc.exe"));
        assert!(!consent_url_ok("https://example.com/\r\nx"));
        assert!(consent_url_ok(
            "https://accounts.google.com/o/oauth2/v2/auth"
        ));
    }

    #[test]
    fn waiting_slot_clears_on_drop_and_cancel_frees_for_retry() {
        let _ = cancel_waiting();
        let (first_guard, _first_cancel) = acquire_waiting().expect("first slot");
        assert_eq!(acquire_waiting().err(), Some(OAuthError::Busy));
        // Dropping the guard clears the slot (even without cancel).
        drop(first_guard);
        let (second_guard, _second_cancel) = acquire_waiting().expect("slot free after drop");
        // Cancel immediately frees the slot for a retry.
        assert!(cancel_waiting());
        let (third_guard, _third_cancel) = acquire_waiting().expect("slot free after cancel");
        // Dropping the cancelled guard must not disturb the newer sign-in.
        drop(second_guard);
        assert_eq!(acquire_waiting().err(), Some(OAuthError::Busy));
        drop(third_guard);
        assert!(!cancel_waiting());
    }

    #[test]
    fn purposes_default_to_mail_and_are_deduplicated() {
        use OAuthPurposeV1::{Calendar, Mail};
        assert_eq!(purposes_of(None), Ok(vec![Purpose::Mail]));
        assert_eq!(purposes_of(Some(Vec::new())), Ok(vec![Purpose::Mail]));
        assert_eq!(purposes_of(Some(vec![Mail])), Ok(vec![Purpose::Mail]));
        assert_eq!(
            purposes_of(Some(vec![Calendar])),
            Ok(vec![Purpose::Calendar])
        );
        assert_eq!(
            purposes_of(Some(vec![Calendar, Mail, Calendar, Mail, Mail])),
            Ok(vec![Purpose::Calendar, Purpose::Mail])
        );
        assert!(
            purposes_of(Some(vec![Mail; 500])).is_ok(),
            "repeats collapse before the bound"
        );
    }

    #[test]
    fn purposes_serialize_as_snake_case_words() {
        assert_eq!(
            serde_json::to_string(&OAuthPurposeV1::Calendar).unwrap(),
            "\"calendar\""
        );
        assert_eq!(
            serde_json::to_string(&OAuthPurposeV1::Mail).unwrap(),
            "\"mail\""
        );
        assert!(serde_json::from_str::<OAuthPurposeV1>("\"contacts\"").is_err());
        assert_eq!(Purpose::from(OAuthPurposeV1::Mail), Purpose::Mail);
        assert_eq!(Purpose::from(OAuthPurposeV1::Calendar), Purpose::Calendar);
    }

    #[test]
    fn errors_map_one_to_one() {
        assert_eq!(
            OAuthErrorV1::from(OAuthError::SignInRequired),
            OAuthErrorV1::SignInRequired
        );
        assert_eq!(
            OAuthErrorV1::from(OAuthError::MissingPermission),
            OAuthErrorV1::MissingPermission
        );
        assert_eq!(
            OAuthErrorV1::from(OAuthError::StateMismatch),
            OAuthErrorV1::StateMismatch
        );
        assert_eq!(
            OAuthErrorV1::from(OAuthError::BrowserUnavailable),
            OAuthErrorV1::BrowserUnavailable
        );
        assert_eq!(
            OAuthErrorV1::BrowserUnavailable.category(),
            "browser_unavailable"
        );
    }

    #[test]
    fn outcome_diagnostic_includes_provider_error_and_codes() {
        let detail = zephium_oauth::ProviderErrorDetail {
            keyword: zephium_oauth::ProviderErrorKeyword::InvalidScope,
            codes: [70011, 50076, 0, 0],
            codes_len: 2,
        };
        assert_eq!(
            format_outcome_diagnostic("sign_in", Some(OAuthErrorV1::Rejected), Some(detail)),
            "oauth: command=sign_in ok=false category=rejected provider_error=invalid_scope codes=70011,50076"
        );
        let no_codes = zephium_oauth::ProviderErrorDetail {
            keyword: zephium_oauth::ProviderErrorKeyword::Other,
            codes: [0; 4],
            codes_len: 0,
        };
        assert_eq!(
            format_outcome_diagnostic(
                "sign_in",
                Some(OAuthErrorV1::SignInRequired),
                Some(no_codes)
            ),
            "oauth: command=sign_in ok=false category=sign_in_required provider_error=other"
        );
        assert_eq!(
            format_outcome_diagnostic("sign_in", Some(OAuthErrorV1::Cancelled), Some(detail)),
            "oauth: command=sign_in ok=false category=cancelled"
        );
    }
}
