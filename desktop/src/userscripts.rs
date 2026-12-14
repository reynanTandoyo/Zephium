//! Fork (T-950): per-site user scripts. Privileged chrome only
//! (`CallerPolicy::Main`). The scripts of a profile live in the store's
//! userscript catalog; every change sends the profile's page programs to the
//! engine, which runs them in matching documents (main world, no native
//! channel). Diagnostics carry counts only, never a script's text, name or
//! any URL.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::WebviewWindow;
use tauri_plugin_dialog::DialogExt;
use zephium_core::ids::{ProfileId, UserscriptId};
use zephium_core::ports::engine::{Engine as _, MAX_USER_SCRIPT_BYTES};
use zephium_core::ports::store::{
    Store as _, UserscriptCatalogLoadOutcome, UserscriptCatalogMutationOutcome,
};
use zephium_core::userscripts::{
    build_userscript_programs, runs_on_the_web, unsupported_grants, DeclaredRunAt, Userscript,
    UserscriptCatalog, UserscriptCatalogError, UserscriptCatalogMutation, UserscriptMetadataError,
    UserscriptRevision,
};

use crate::{authorize, write_diagnostic, CallerPolicy};

/// How long one store round trip may take before the command gives up.
const STORE_WAIT: Duration = Duration::from_secs(10);

static ENGINE: OnceLock<Arc<zephium_engine::WebviewEngine>> = OnceLock::new();
/// Profiles whose programs the engine already holds this run.
static PUSHED: Mutex<Option<HashSet<ProfileId>>> = Mutex::new(None);

pub(crate) fn install(engine: Arc<zephium_engine::WebviewEngine>) {
    let _ = ENGINE.set(engine);
}

/// Why a change did not happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UserscriptProblemV1 {
    /// The pick was cancelled; nothing is wrong.
    Cancelled,
    /// The store could not be reached or refused.
    Unavailable,
    /// Another change got in first; the list is current, try again.
    Busy,
    TooMany,
    TooLarge,
    NotText,
    MissingHeader,
    MissingFooter,
    MissingName,
    MissingMatches,
    InvalidMatches,
    /// Some other metadata line is not valid.
    InvalidMetadata,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub(crate) struct UserscriptViewV1 {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) version: Option<String>,
    pub(crate) enabled: bool,
    /// The canonical `@match` patterns, includes only.
    pub(crate) matches: Vec<String>,
    /// Runs as soon as the document exists instead of once it is parsed.
    pub(crate) at_start: bool,
    /// False when no pattern can match a web page, so the script never runs.
    pub(crate) runs: bool,
    /// `@grant` names Zephium does not provide.
    pub(crate) unsupported_grants: Vec<String>,
    #[specta(type = f64)]
    pub(crate) bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub(crate) struct UserscriptsV1 {
    pub(crate) scripts: Vec<UserscriptViewV1>,
    pub(crate) problem: Option<UserscriptProblemV1>,
}

fn nothing(problem: UserscriptProblemV1) -> UserscriptsV1 {
    UserscriptsV1 {
        scripts: Vec::new(),
        problem: Some(problem),
    }
}

fn profile_of(value: &str) -> Option<ProfileId> {
    ProfileId::parse(value).filter(|id| id.to_string() == value)
}

fn script_of(value: &str) -> Option<UserscriptId> {
    UserscriptId::parse(value).filter(|id| id.to_string() == value)
}

fn view(script: &Userscript) -> UserscriptViewV1 {
    UserscriptViewV1 {
        id: script.id.to_string(),
        name: script.metadata.name.to_string(),
        description: script.metadata.description.as_deref().map(str::to_owned),
        version: script.metadata.version.as_deref().map(str::to_owned),
        enabled: script.enabled,
        matches: script
            .metadata
            .matches
            .includes()
            .iter()
            .map(ToString::to_string)
            .collect(),
        at_start: matches!(
            script.metadata.run_at,
            Some(DeclaredRunAt::Supported(
                zephium_core::ports::engine::RunAt::DocumentStart
            ))
        ),
        runs: runs_on_the_web(script),
        unsupported_grants: unsupported_grants(script),
        bytes: script.source.len() as u64,
    }
}

fn views(catalog: &UserscriptCatalog) -> Vec<UserscriptViewV1> {
    catalog.scripts().iter().map(view).collect()
}

/// What is wrong with `source`, in the words of a closed set.
fn problem_of(error: &UserscriptCatalogError) -> UserscriptProblemV1 {
    match error {
        UserscriptCatalogError::SourceTooLarge { .. } => UserscriptProblemV1::TooLarge,
        UserscriptCatalogError::InvalidMetadata { error, .. } => match error {
            UserscriptMetadataError::SourceTooLarge { .. } => UserscriptProblemV1::TooLarge,
            UserscriptMetadataError::MissingHeader | UserscriptMetadataError::EmptySource => {
                UserscriptProblemV1::MissingHeader
            }
            UserscriptMetadataError::MissingFooter => UserscriptProblemV1::MissingFooter,
            UserscriptMetadataError::MissingName => UserscriptProblemV1::MissingName,
            UserscriptMetadataError::MissingMatches => UserscriptProblemV1::MissingMatches,
            UserscriptMetadataError::InvalidMatches(_) => UserscriptProblemV1::InvalidMatches,
            _ => UserscriptProblemV1::InvalidMetadata,
        },
        _ => UserscriptProblemV1::InvalidMetadata,
    }
}

async fn load(profile: ProfileId) -> Result<UserscriptCatalog, UserscriptProblemV1> {
    let store = crate::APP_STORE
        .get()
        .ok_or(UserscriptProblemV1::Unavailable)?;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let admitted = store.load_userscript_catalog(
        profile,
        Box::new(move |outcome| {
            let _ = sender.send(outcome);
        }),
    );
    if !admitted {
        return Err(UserscriptProblemV1::Unavailable);
    }
    match tokio::time::timeout(STORE_WAIT, receiver).await {
        Ok(Ok(UserscriptCatalogLoadOutcome::Loaded(catalog))) => Ok(catalog),
        _ => Err(UserscriptProblemV1::Unavailable),
    }
}

async fn mutate(
    profile: ProfileId,
    catalog: &UserscriptCatalog,
    mutation: UserscriptCatalogMutation,
) -> Result<(), UserscriptProblemV1> {
    let store = crate::APP_STORE
        .get()
        .ok_or(UserscriptProblemV1::Unavailable)?;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let admitted = store.mutate_userscript_catalog(
        profile,
        catalog.revision(),
        mutation,
        Box::new(move |outcome| {
            let _ = sender.send(outcome);
        }),
    );
    if !admitted {
        return Err(UserscriptProblemV1::Unavailable);
    }
    match tokio::time::timeout(STORE_WAIT, receiver).await {
        Ok(Ok(UserscriptCatalogMutationOutcome::Applied(_))) => Ok(()),
        Ok(Ok(UserscriptCatalogMutationOutcome::Conflict { .. })) => Err(UserscriptProblemV1::Busy),
        Ok(Ok(UserscriptCatalogMutationOutcome::Invalid)) => {
            Err(UserscriptProblemV1::InvalidMetadata)
        }
        _ => Err(UserscriptProblemV1::Unavailable),
    }
}

/// Sends the profile's programs to the engine and notes the profile as done.
fn push(profile: ProfileId, catalog: &UserscriptCatalog) {
    let built = build_userscript_programs(catalog.scripts());
    write_diagnostic(format_args!(
        "user scripts: {} programs built, {} enabled scripts left out",
        built.programs.len(),
        built.skipped
    ));
    if let Some(engine) = ENGINE.get() {
        engine.set_user_scripts(
            profile,
            built
                .programs
                .into_iter()
                .map(|program| Arc::from(program.source))
                .collect(),
        );
    }
    PUSHED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert_with(HashSet::new)
        .insert(profile);
}

/// The answer after a change: the fresh list, with `problem` when it failed.
async fn answer(profile: ProfileId, problem: Option<UserscriptProblemV1>) -> UserscriptsV1 {
    match load(profile).await {
        Ok(catalog) => {
            if problem.is_none() {
                push(profile, &catalog);
            }
            UserscriptsV1 {
                scripts: views(&catalog),
                problem,
            }
        }
        Err(failure) => nothing(problem.unwrap_or(failure)),
    }
}

/// Makes sure the engine holds a profile's programs: called as the chrome
/// shows the profile, once per run.
pub(crate) fn observe_items(state: &zephium_ipc::ItemsState) {
    let Some(profile) = state.profile.as_ref().and_then(|profile| {
        if profile.kind == zephium_ipc::ProfileKindView::Incognito {
            return None;
        }
        ProfileId::parse(&profile.id)
    }) else {
        return;
    };
    let fresh = PUSHED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert_with(HashSet::new)
        .insert(profile);
    if !fresh || ENGINE.get().is_none() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        match load(profile).await {
            Ok(catalog) => push(profile, &catalog),
            Err(_) => {
                // Try again at the next projection.
                PUSHED
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .get_or_insert_with(HashSet::new)
                    .remove(&profile);
            }
        }
    });
}

/// The user scripts of `profile`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn userscripts_list(caller: WebviewWindow, profile: String) -> UserscriptsV1 {
    if !authorize(&caller, CallerPolicy::Main, "userscripts_list") {
        return nothing(UserscriptProblemV1::Unavailable);
    }
    let Some(profile) = profile_of(&profile) else {
        return nothing(UserscriptProblemV1::Unavailable);
    };
    match load(profile).await {
        Ok(catalog) => UserscriptsV1 {
            scripts: views(&catalog),
            problem: None,
        },
        Err(problem) => nothing(problem),
    }
}

/// The source of one script, for the editor.
#[tauri::command]
#[specta::specta]
pub(crate) async fn userscripts_source(
    caller: WebviewWindow,
    profile: String,
    id: String,
) -> Option<String> {
    if !authorize(&caller, CallerPolicy::Main, "userscripts_source") {
        return None;
    }
    let (profile, id) = (profile_of(&profile)?, script_of(&id)?);
    let catalog = load(profile).await.ok()?;
    catalog.get(id).map(|script| script.source.to_string())
}

fn check(source: &str) -> Result<Arc<str>, UserscriptProblemV1> {
    if source.len() > MAX_USER_SCRIPT_BYTES {
        return Err(UserscriptProblemV1::TooLarge);
    }
    let source: Arc<str> = Arc::from(source);
    Userscript::from_source(
        UserscriptId::generate(),
        UserscriptRevision::INITIAL,
        true,
        source.clone(),
    )
    .map(|_| source)
    .map_err(|error| problem_of(&error))
}

async fn save_source(profile: ProfileId, id: Option<UserscriptId>, source: &str) -> UserscriptsV1 {
    let source = match check(source) {
        Ok(source) => source,
        Err(problem) => return answer(profile, Some(problem)).await,
    };
    let catalog = match load(profile).await {
        Ok(catalog) => catalog,
        Err(problem) => return nothing(problem),
    };
    let mutation = match id {
        None => {
            if catalog.scripts().len() >= zephium_core::userscripts::MAX_USERSCRIPTS_PER_PROFILE {
                return answer(profile, Some(UserscriptProblemV1::TooMany)).await;
            }
            UserscriptCatalogMutation::Install {
                id: UserscriptId::generate(),
                enabled: true,
                source,
            }
        }
        Some(id) => match catalog.get(id) {
            Some(existing) => UserscriptCatalogMutation::UpdateSource {
                id,
                expected: existing.revision,
                source,
            },
            None => return answer(profile, Some(UserscriptProblemV1::Busy)).await,
        },
    };
    let problem = mutate(profile, &catalog, mutation).await.err();
    answer(profile, problem).await
}

/// Adds a script from pasted source, or replaces `id`'s source.
#[tauri::command]
#[specta::specta]
pub(crate) async fn userscripts_save(
    caller: WebviewWindow,
    profile: String,
    id: Option<String>,
    source: String,
) -> UserscriptsV1 {
    if !authorize(&caller, CallerPolicy::Main, "userscripts_save") {
        return nothing(UserscriptProblemV1::Unavailable);
    }
    let Some(profile) = profile_of(&profile) else {
        return nothing(UserscriptProblemV1::Unavailable);
    };
    let id = match id.as_deref() {
        None => None,
        Some(id) => match script_of(id) {
            Some(id) => Some(id),
            None => return nothing(UserscriptProblemV1::Unavailable),
        },
    };
    save_source(profile, id, &source).await
}

/// Adds a script from a `.user.js` file the person picks.
#[tauri::command]
#[specta::specta]
pub(crate) async fn userscripts_import(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    profile: String,
) -> UserscriptsV1 {
    if !authorize(&caller, CallerPolicy::Main, "userscripts_import") {
        return nothing(UserscriptProblemV1::Unavailable);
    }
    let Some(profile) = profile_of(&profile) else {
        return nothing(UserscriptProblemV1::Unavailable);
    };
    let picker = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        picker
            .dialog()
            .file()
            .set_title("Import a User Script")
            .add_filter("User scripts", &["js"])
            .blocking_pick_file()
    })
    .await
    .ok()
    .flatten();
    let Some(picked) = picked else {
        return answer(profile, Some(UserscriptProblemV1::Cancelled)).await;
    };
    let path = match picked {
        tauri_plugin_dialog::FilePath::Path(path) => path,
        tauri_plugin_dialog::FilePath::Url(url) => match url.to_file_path() {
            Ok(path) => path,
            Err(()) => return answer(profile, Some(UserscriptProblemV1::NotText)).await,
        },
    };
    let read = tokio::task::spawn_blocking(move || -> Result<String, UserscriptProblemV1> {
        let metadata = std::fs::metadata(&path).map_err(|_| UserscriptProblemV1::NotText)?;
        if !metadata.is_file() || metadata.len() > MAX_USER_SCRIPT_BYTES as u64 {
            return Err(UserscriptProblemV1::TooLarge);
        }
        let bytes = std::fs::read(&path).map_err(|_| UserscriptProblemV1::NotText)?;
        String::from_utf8(bytes).map_err(|_| UserscriptProblemV1::NotText)
    })
    .await;
    match read {
        Ok(Ok(source)) => save_source(profile, None, &source).await,
        Ok(Err(problem)) => answer(profile, Some(problem)).await,
        Err(_) => answer(profile, Some(UserscriptProblemV1::Unavailable)).await,
    }
}

/// Turns a script on or off.
#[tauri::command]
#[specta::specta]
pub(crate) async fn userscripts_enable(
    caller: WebviewWindow,
    profile: String,
    id: String,
    enabled: bool,
) -> UserscriptsV1 {
    if !authorize(&caller, CallerPolicy::Main, "userscripts_enable") {
        return nothing(UserscriptProblemV1::Unavailable);
    }
    let (Some(profile), Some(id)) = (profile_of(&profile), script_of(&id)) else {
        return nothing(UserscriptProblemV1::Unavailable);
    };
    let catalog = match load(profile).await {
        Ok(catalog) => catalog,
        Err(problem) => return nothing(problem),
    };
    let Some(existing) = catalog.get(id) else {
        return answer(profile, Some(UserscriptProblemV1::Busy)).await;
    };
    let problem = mutate(
        profile,
        &catalog,
        UserscriptCatalogMutation::SetEnabled {
            id,
            expected: existing.revision,
            enabled,
        },
    )
    .await
    .err();
    answer(profile, problem).await
}

/// Deletes a script.
#[tauri::command]
#[specta::specta]
pub(crate) async fn userscripts_delete(
    caller: WebviewWindow,
    profile: String,
    id: String,
) -> UserscriptsV1 {
    if !authorize(&caller, CallerPolicy::Main, "userscripts_delete") {
        return nothing(UserscriptProblemV1::Unavailable);
    }
    let (Some(profile), Some(id)) = (profile_of(&profile), script_of(&id)) else {
        return nothing(UserscriptProblemV1::Unavailable);
    };
    let catalog = match load(profile).await {
        Ok(catalog) => catalog,
        Err(problem) => return nothing(problem),
    };
    let Some(existing) = catalog.get(id) else {
        return answer(profile, Some(UserscriptProblemV1::Busy)).await;
    };
    let problem = mutate(
        profile,
        &catalog,
        UserscriptCatalogMutation::Delete {
            id,
            expected: existing.revision,
        },
    )
    .await
    .err();
    answer(profile, problem).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "// ==UserScript==\n// @name T\n// @match https://example.com/*\n// ==/UserScript==\nconsole.log(1);\n";

    #[test]
    fn a_valid_script_passes_the_check() {
        assert!(check(GOOD).is_ok());
    }

    #[test]
    fn broken_scripts_are_refused_with_a_closed_reason() {
        assert_eq!(
            check("alert(1)").unwrap_err(),
            UserscriptProblemV1::MissingHeader
        );
        assert_eq!(
            check("// ==UserScript==\n// @name T\n// @match https://a.com/*\n").unwrap_err(),
            UserscriptProblemV1::MissingFooter
        );
        assert_eq!(
            check("// ==UserScript==\n// @match https://a.com/*\n// ==/UserScript==\n")
                .unwrap_err(),
            UserscriptProblemV1::MissingName
        );
        assert_eq!(
            check("// ==UserScript==\n// @name T\n// ==/UserScript==\n").unwrap_err(),
            UserscriptProblemV1::MissingMatches
        );
        assert_eq!(
            check("// ==UserScript==\n// @name T\n// @match nonsense\n// ==/UserScript==\n")
                .unwrap_err(),
            UserscriptProblemV1::InvalidMatches
        );
        let huge = format!("{GOOD}//{}", "x".repeat(MAX_USER_SCRIPT_BYTES));
        assert_eq!(check(&huge).unwrap_err(), UserscriptProblemV1::TooLarge);
    }

    #[test]
    fn ids_must_be_canonical() {
        let id = "01HZX3J5Q4F0Y8N9W2E6R7T1M3";
        assert!(profile_of(id).is_some());
        assert!(profile_of(&id.to_lowercase()).is_none());
        assert!(script_of(id).is_some());
        assert!(profile_of("").is_none());
        assert!(script_of("../x").is_none());
    }

    #[test]
    fn the_view_lists_the_patterns_and_unsupported_grants() {
        let source = "// ==UserScript==\n// @name T\n// @match https://example.com/*\n// @grant GM_xmlhttpRequest\n// @run-at document-start\n// ==/UserScript==\n1;\n";
        let script = Userscript::from_source(
            UserscriptId::generate(),
            UserscriptRevision::INITIAL,
            true,
            Arc::from(source),
        )
        .unwrap();
        let shown = view(&script);
        assert_eq!(shown.matches, vec!["https://example.com/*".to_owned()]);
        assert_eq!(
            shown.unsupported_grants,
            vec!["GM_xmlhttpRequest".to_owned()]
        );
        assert!(shown.at_start && shown.runs && shown.enabled);
    }
}
