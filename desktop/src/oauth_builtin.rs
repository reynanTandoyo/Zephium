//! Fork-owned (T-233, DEC-025): the built-in Google and Microsoft clients for
//! Mail and Calendar sign-in.
//!
//! The client IDs of Zephium's Google "Desktop app" and Microsoft public-client
//! registrations are constants here (an ID is not a secret). The client secret is never in the source: the
//! build reads it from the git-ignored `desktop/oauth-builtin.local.json` or
//! the `ZEPHIUM_GOOGLE_CLIENT_SECRET` variable (`../oauth_builtin_config.rs`)
//! and compiles it in. Without it a build has no built-in Google client and the
//! person supplies their own, as before. The Microsoft client is public: it
//! has no secret and is always built in.
//!
//! An account made with the built-in client stores its secret in the OS vault
//! next to its refresh token, exactly like one made with the person's own
//! client, so a refresh never reads the compiled-in value.
use super::*;
use crate::oauth::OAuthProviderV1;
use zeroize::Zeroizing;

#[cfg(test)]
#[allow(dead_code)]
#[path = "../oauth_builtin_config.rs"]
mod config;

/// Zephium's Google desktop client ID. Not a secret.
const GOOGLE_CLIENT_ID: &str =
    "121027207736-dlm1claan60ia88s348smn2h8k74cioj.apps.googleusercontent.com";

/// Zephium's Microsoft public-client ID (multi-tenant and personal accounts).
/// Not a secret, and no secret exists for it.
const MICROSOFT_CLIENT_ID: &str = "67f44f39-c00c-4204-945f-9dd078ce128e";

/// Compiled in by `build.rs`; `None` when the build had no secret.
const GOOGLE_CLIENT_SECRET: Option<&str> = option_env!("ZEPHIUM_GOOGLE_CLIENT_SECRET");

/// A built-in client. Its `Debug` output never shows the secret.
#[derive(Clone, Copy)]
pub(crate) struct BuiltIn {
    id: &'static str,
    secret: Option<&'static str>,
}

impl std::fmt::Debug for BuiltIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BuiltIn")
            .field("id", &self.id)
            .field("secret", &"<redacted>")
            .finish()
    }
}

/// The built-in client of a provider, if this build has one.
pub(crate) fn built_in(provider: OAuthProviderV1) -> Option<BuiltIn> {
    match provider {
        OAuthProviderV1::Google => of(GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET),
        OAuthProviderV1::Microsoft => public(MICROSOFT_CLIENT_ID),
    }
}

fn of(id: &'static str, secret: Option<&'static str>) -> Option<BuiltIn> {
    let secret = secret.filter(|secret| zephium_oauth::provider::client_secret_ok(secret))?;
    (!id.trim().is_empty()).then_some(BuiltIn {
        id,
        secret: Some(secret),
    })
}

fn public(id: &'static str) -> Option<BuiltIn> {
    (!id.trim().is_empty()).then_some(BuiltIn { id, secret: None })
}

/// The client a sign-in uses: `(client id, client secret)`.
///
/// A blank client ID with a built-in client means the built-in one. A client
/// ID the person typed always wins and keeps their own secret; typing the
/// built-in ID itself without a secret still gets the built-in secret.
pub(crate) fn resolve(
    built_in: Option<BuiltIn>,
    client_id: &str,
    client_secret: Option<Zeroizing<String>>,
) -> (String, Option<Zeroizing<String>>) {
    let client_id = client_id.trim();
    match built_in {
        Some(own) if client_id.is_empty() || (client_id == own.id && client_secret.is_none()) => (
            own.id.to_owned(),
            own.secret.map(|secret| Zeroizing::new(secret.to_owned())),
        ),
        _ => (client_id.to_owned(), client_secret),
    }
}

/// The secret a new sign-in of an account that exists already uses (T-779).
/// The built-in client always takes its compiled-in secret (`None` here lets
/// [`resolve`] supply it, so a secret changed in a later build is used); any
/// other client takes the secret stored with the account, which a Google
/// "Desktop app" client needs and the person typed only once.
pub(crate) fn again_secret(
    built_in: Option<BuiltIn>,
    client_id: &str,
    stored: Option<Zeroizing<String>>,
) -> Option<Zeroizing<String>> {
    match built_in {
        Some(own) if client_id.trim() == own.id => None,
        _ => stored,
    }
}

/// Which providers have a built-in client in this build. Names only: neither
/// the ID nor the secret ever reaches the frame.
#[tauri::command]
#[specta::specta]
pub(crate) fn oauth_builtin_providers(caller: WebviewWindow) -> Vec<OAuthProviderV1> {
    if !authorize(&caller, CallerPolicy::Main, "oauth_builtin_providers") {
        return Vec::new();
    }
    [OAuthProviderV1::Google, OAuthProviderV1::Microsoft]
        .into_iter()
        .filter(|provider| built_in(*provider).is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "built-in-id.apps.googleusercontent.com";
    const SECRET: &str = "TESTSECRET-built_in";

    fn own() -> Option<BuiltIn> {
        of(ID, Some(SECRET))
    }

    fn typed(secret: &str) -> Option<Zeroizing<String>> {
        Some(Zeroizing::new(secret.to_owned()))
    }

    fn shown(pair: &(String, Option<Zeroizing<String>>)) -> (&str, Option<&str>) {
        (pair.0.as_str(), pair.1.as_ref().map(|s| s.as_str()))
    }

    #[test]
    fn a_blank_id_uses_the_built_in_client() {
        for blank in ["", "   ", "\t\n"] {
            assert_eq!(shown(&resolve(own(), blank, None)), (ID, Some(SECRET)));
        }
        // A secret typed next to a blank ID cannot belong to the built-in client.
        assert_eq!(
            shown(&resolve(own(), "", typed("someone-elses"))),
            (ID, Some(SECRET))
        );
    }

    #[test]
    fn the_persons_own_client_wins_with_their_own_secret() {
        assert_eq!(
            shown(&resolve(own(), " mine.apps ", typed("mine"))),
            ("mine.apps", Some("mine"))
        );
        // Their client never borrows the built-in secret.
        assert_eq!(shown(&resolve(own(), "mine", None)), ("mine", None));
    }

    #[test]
    fn typing_the_built_in_id_without_a_secret_still_works() {
        assert_eq!(shown(&resolve(own(), ID, None)), (ID, Some(SECRET)));
        assert_eq!(
            shown(&resolve(own(), ID, typed("explicit"))),
            (ID, Some("explicit"))
        );
    }

    #[test]
    fn without_a_built_in_client_nothing_changes() {
        assert_eq!(shown(&resolve(None, "  ", None)), ("", None));
        assert_eq!(
            shown(&resolve(None, " mine ", typed("s"))),
            ("mine", Some("s"))
        );
    }

    #[test]
    fn signing_in_again_uses_the_built_in_secret_or_the_stored_one() {
        // The built-in client: the stored copy is ignored, resolve supplies it.
        assert!(again_secret(own(), ID, typed("stored-old")).is_none());
        assert_eq!(
            shown(&resolve(
                own(),
                ID,
                again_secret(own(), ID, typed("stored-old"))
            )),
            (ID, Some(SECRET))
        );
        // The person's own client keeps the secret stored with the account.
        assert_eq!(
            shown(&resolve(
                own(),
                "mine.apps",
                again_secret(own(), "mine.apps", typed("stored"))
            )),
            ("mine.apps", Some("stored"))
        );
        // A public client with nothing stored signs in without a secret.
        assert_eq!(
            shown(&resolve(None, "mine", again_secret(None, "mine", None))),
            ("mine", None)
        );
    }

    #[test]
    fn a_missing_or_unusable_secret_means_no_built_in_client() {
        assert!(of(ID, None).is_none());
        assert!(of(ID, Some("")).is_none());
        assert!(of(ID, Some("has space")).is_none());
        assert!(of("", Some(SECRET)).is_none());
    }

    #[test]
    fn microsoft_is_always_built_in_without_a_secret() {
        let ms = built_in(OAuthProviderV1::Microsoft).expect("built in");
        assert_eq!(ms.id, MICROSOFT_CLIENT_ID);
        assert!(ms.secret.is_none());
        assert_eq!(
            shown(&resolve(Some(ms), "", None)),
            (MICROSOFT_CLIENT_ID, None)
        );
        assert_eq!(
            shown(&resolve(Some(ms), "mine", typed("x"))),
            ("mine", Some("x"))
        );
    }

    #[test]
    fn the_built_in_client_never_prints_its_secret() {
        let text = format!("{:?} {:#?}", own(), own());
        assert!(text.contains(ID));
        assert!(!text.contains(SECRET));
        assert!(text.contains("redacted"));
    }

    #[test]
    fn the_constant_ids_are_ids_and_never_secrets() {
        assert_eq!(MICROSOFT_CLIENT_ID.len(), 36);
        assert!(GOOGLE_CLIENT_ID.ends_with(".apps.googleusercontent.com"));
        assert!(!GOOGLE_CLIENT_ID.contains("GOCSPX"));
    }

    #[test]
    fn the_build_step_decides_whether_google_has_a_built_in_client() {
        // `build.rs` compiles the secret in only when the file or variable had one.
        assert_eq!(
            built_in(OAuthProviderV1::Google).is_some(),
            GOOGLE_CLIENT_SECRET.is_some_and(zephium_oauth::provider::client_secret_ok)
        );
    }

    #[test]
    fn the_built_in_state_serialises_as_names_only() {
        let names = vec![OAuthProviderV1::Google, OAuthProviderV1::Microsoft];
        assert_eq!(
            serde_json::to_string(&names).unwrap(),
            "[\"google\",\"microsoft\"]"
        );
    }
}
