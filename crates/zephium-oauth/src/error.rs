//! The closed error set. No variant carries server or browser text.

use serde::{Deserialize, Serialize};

/// Why an OAuth operation failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum OAuthError {
    /// An argument was malformed or out of bounds.
    #[error("invalid input")]
    InvalidInput,
    /// The person cancelled the sign-in.
    #[error("cancelled")]
    Cancelled,
    /// Nobody finished the consent in time.
    #[error("timeout")]
    Timeout,
    /// The provider could not be reached.
    #[error("offline")]
    Offline,
    /// The person declined, or the provider refused the consent.
    #[error("denied")]
    Denied,
    /// The person did not give a permission that was asked for.
    #[error("permission missing")]
    MissingPermission,
    /// The redirect carried the wrong `state`: the response was not for this sign-in.
    #[error("state mismatch")]
    StateMismatch,
    /// The provider or the browser sent something that is not valid OAuth.
    #[error("protocol")]
    Protocol,
    /// The token endpoint refused the request (wrong client ID, for example).
    #[error("rejected")]
    Rejected,
    /// The refresh token is revoked or expired: sign in again.
    #[error("sign-in required")]
    SignInRequired,
    /// The OS vault failed or refused access.
    #[error("credentials")]
    Credentials,
    /// Another sign-in is already waiting.
    #[error("busy")]
    Busy,
    /// The platform has no vault.
    #[error("unsupported")]
    Unsupported,
    /// Neither the system browser nor an in-app tab could open the sign-in page.
    #[error("browser unavailable")]
    BrowserUnavailable,
    /// A local failure that is none of the above.
    #[error("internal")]
    Internal,
}

impl From<zephium_credentials::VaultError> for OAuthError {
    fn from(_: zephium_credentials::VaultError) -> Self {
        Self::Credentials
    }
}

/// `Result` over [`OAuthError`].
pub type Result<T> = std::result::Result<T, OAuthError>;

/// Maximum number of numeric provider error codes kept per refused response.
pub const MAX_PROVIDER_ERROR_CODES: usize = 4;

/// Fixed allow-list of OAuth 2.0 / OIDC `error` keywords. Any other server
/// string maps to [`Self::Other`] so arbitrary server text is never kept.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderErrorKeyword {
    /// `invalid_request`
    InvalidRequest,
    /// `invalid_client`
    InvalidClient,
    /// `invalid_grant`
    InvalidGrant,
    /// `unauthorized_client`
    UnauthorizedClient,
    /// `unsupported_grant_type`
    UnsupportedGrantType,
    /// `invalid_scope`
    InvalidScope,
    /// `access_denied`
    AccessDenied,
    /// `interaction_required`
    InteractionRequired,
    /// `consent_required`
    ConsentRequired,
    /// `temporarily_unavailable`
    TemporarilyUnavailable,
    /// Any keyword outside the fixed allow-list.
    Other,
}

impl ProviderErrorKeyword {
    /// Maps a raw OAuth `error` wire value onto the closed allow-list.
    pub fn from_wire(raw: &str) -> Self {
        match raw {
            "invalid_request" => Self::InvalidRequest,
            "invalid_client" => Self::InvalidClient,
            "invalid_grant" => Self::InvalidGrant,
            "unauthorized_client" => Self::UnauthorizedClient,
            "unsupported_grant_type" => Self::UnsupportedGrantType,
            "invalid_scope" => Self::InvalidScope,
            "access_denied" => Self::AccessDenied,
            "interaction_required" => Self::InteractionRequired,
            "consent_required" => Self::ConsentRequired,
            "temporarily_unavailable" => Self::TemporarilyUnavailable,
            _ => Self::Other,
        }
    }

    /// Stable wire name for diagnostics logging.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::InvalidClient => "invalid_client",
            Self::InvalidGrant => "invalid_grant",
            Self::UnauthorizedClient => "unauthorized_client",
            Self::UnsupportedGrantType => "unsupported_grant_type",
            Self::InvalidScope => "invalid_scope",
            Self::AccessDenied => "access_denied",
            Self::InteractionRequired => "interaction_required",
            Self::ConsentRequired => "consent_required",
            Self::TemporarilyUnavailable => "temporarily_unavailable",
            Self::Other => "other",
        }
    }
}

/// Sanitized provider error metadata from a refused token response.
/// Never carries `error_description`, tokens, URLs, or free-form server text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderErrorDetail {
    /// Allow-listed OAuth `error` keyword (or [`ProviderErrorKeyword::Other`]).
    pub keyword: ProviderErrorKeyword,
    /// Up to [`MAX_PROVIDER_ERROR_CODES`] numeric provider error codes.
    pub codes: [u64; MAX_PROVIDER_ERROR_CODES],
    /// Number of valid entries in `codes` (`0..=MAX_PROVIDER_ERROR_CODES`).
    pub codes_len: u8,
}

impl ProviderErrorDetail {
    /// The slice of valid numeric provider error codes.
    pub fn codes(&self) -> &[u64] {
        let len = usize::from(self.codes_len).min(MAX_PROVIDER_ERROR_CODES);
        &self.codes[..len]
    }
}
