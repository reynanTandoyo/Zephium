//! Per-site Boost (fork T-960): force dark, font stack, and reset per site.
//!
//! Boosts are stored as one reserved style entry (`id = "boost"`) through the
//! existing `page_assist` site-style pipeline so they ride the CSS allow-list
//! validator (`zephium_page_assist::css::validate`) and the engine's
//! `set_page_style` / `content_style.js` injection.

use super::*;
use serde::{Deserialize, Serialize};

pub(crate) const BOOST_STYLE_ID: &str = "boost";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SiteBoostFontV1 {
    #[default]
    Default,
    Sans,
    Serif,
    Mono,
    Dyslexia,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
pub(crate) struct SiteBoostV1 {
    pub(crate) site: Option<String>,
    pub(crate) force_dark: bool,
    pub(crate) font: SiteBoostFontV1,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
struct StoredBoost {
    force_dark: bool,
    font: SiteBoostFontV1,
}

fn boost_key(profile: &zephium_core::ids::ProfileId, site: &str) -> String {
    format!("page_assist.boost.{profile}.{site}")
}

fn boost_summary(force_dark: bool, font: SiteBoostFontV1) -> String {
    let mut parts: Vec<&'static str> = Vec::new();
    if force_dark {
        parts.push("dark");
    }
    match font {
        SiteBoostFontV1::Default => {}
        SiteBoostFontV1::Sans => parts.push("sans"),
        SiteBoostFontV1::Serif => parts.push("serif"),
        SiteBoostFontV1::Mono => parts.push("mono"),
        SiteBoostFontV1::Dyslexia => parts.push("dyslexia"),
    }
    if parts.is_empty() {
        "Boost".to_owned()
    } else {
        format!("Boost: {}", parts.join(", "))
    }
}

/// Generates CSS for a per-site boost. Returns `None` when both options are at
/// their default values. Never emits `url()`, `@import`, or any external load.
pub(crate) fn generate_boost_css(force_dark: bool, font: SiteBoostFontV1) -> Option<String> {
    if !force_dark && font == SiteBoostFontV1::Default {
        return None;
    }
    let mut css = String::new();
    if force_dark {
        css.push_str(
            "html { color-scheme: dark; filter: invert(0.9) hue-rotate(180deg); }\n\
             img, video, picture, canvas, svg { filter: invert(1) hue-rotate(180deg); }\n",
        );
    }
    let font_rule = match font {
        SiteBoostFontV1::Default => None,
        SiteBoostFontV1::Sans => Some(
            "body, p, li, td, th, blockquote, article { font-family: system-ui, -apple-system, \"Segoe UI\", Roboto, sans-serif; }\n",
        ),
        SiteBoostFontV1::Serif => Some(
            "body, p, li, td, th, blockquote, article { font-family: Georgia, \"Times New Roman\", serif; }\n",
        ),
        SiteBoostFontV1::Mono => Some(
            "body, p, li, td, th, blockquote, article { font-family: ui-monospace, \"Cascadia Mono\", Consolas, monospace; }\n",
        ),
        SiteBoostFontV1::Dyslexia => Some(
            "body, p, li, td, th, blockquote, article { font-family: \"OpenDyslexic\", \"Comic Sans MS\", Verdana, Arial, sans-serif; letter-spacing: 0.04em; word-spacing: 0.12em; line-height: 1.6; }\n",
        ),
    };
    if let Some(rule) = font_rule {
        css.push_str(rule);
    }
    Some(css)
}

fn load_stored(
    store: &dyn zephium_core::ports::store::Store,
    profile: &zephium_core::ids::ProfileId,
    site: &str,
) -> StoredBoost {
    store
        .app_setting(&boost_key(profile, site))
        .and_then(|raw| serde_json::from_str::<StoredBoost>(&raw).ok())
        .unwrap_or_default()
}

fn save_stored(
    store: &dyn zephium_core::ports::store::Store,
    profile: &zephium_core::ids::ProfileId,
    site: &str,
    boost: Option<StoredBoost>,
) {
    let key = boost_key(profile, site);
    match boost {
        Some(value) => {
            if let Ok(json) = serde_json::to_string(&value) {
                let _ = store.set_app_setting(key, json);
            }
        }
        None => {
            let _ = store.set_app_setting(key, String::new());
        }
    }
}

/// Reads the current per-site boost state for `tab`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn site_boost_get(caller: WebviewWindow, tab: String) -> SiteBoostV1 {
    if !page_assist::allowed(&caller, "site_boost_get") {
        return SiteBoostV1::default();
    }
    #[cfg(feature = "work-product")]
    {
        let Some((profile, site, enabled)) = page_assist::tab_site_style(&tab, BOOST_STYLE_ID)
        else {
            return SiteBoostV1::default();
        };
        if !enabled {
            return SiteBoostV1 {
                site: Some(site),
                force_dark: false,
                font: SiteBoostFontV1::Default,
            };
        }
        let stored = page_assist::store()
            .map(|store| load_stored(store.as_ref(), &profile, &site))
            .unwrap_or_default();
        SiteBoostV1 {
            site: Some(site),
            force_dark: stored.force_dark,
            font: stored.font,
        }
    }
    #[cfg(not(feature = "work-product"))]
    {
        let _ = tab;
        SiteBoostV1::default()
    }
}

/// Updates (or resets when `force_dark == false && font == Default`) the
/// per-site boost for `tab`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn site_boost_set(
    caller: WebviewWindow,
    tab: String,
    force_dark: bool,
    font: SiteBoostFontV1,
) -> SiteBoostV1 {
    if !page_assist::allowed(&caller, "site_boost_set") {
        return SiteBoostV1::default();
    }
    #[cfg(feature = "work-product")]
    {
        let css = generate_boost_css(force_dark, font);
        let summary = boost_summary(force_dark, font);
        let Some((profile, site)) =
            page_assist::upsert_reserved_style(&tab, BOOST_STYLE_ID, &summary, css.as_deref())
        else {
            work_provider::record_diagnostic(
                "boost",
                &format!("set_skipped dark={force_dark} font={font:?}"),
            );
            return SiteBoostV1::default();
        };
        if let Some(store) = page_assist::store() {
            let value = if css.is_some() {
                Some(StoredBoost { force_dark, font })
            } else {
                None
            };
            save_stored(store.as_ref(), &profile, &site, value);
        }
        work_provider::record_diagnostic(
            "boost",
            &format!(
                "set_applied dark={force_dark} font={font:?} css_bytes={}",
                css.as_ref().map_or(0, String::len)
            ),
        );
        SiteBoostV1 {
            site: Some(site),
            force_dark,
            font,
        }
    }
    #[cfg(not(feature = "work-product"))]
    {
        let _ = (tab, force_dark, font);
        SiteBoostV1::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_boost_generates_no_css() {
        assert!(generate_boost_css(false, SiteBoostFontV1::Default).is_none());
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn all_boost_combinations_pass_css_validator() {
        for dark in [false, true] {
            for font in [
                SiteBoostFontV1::Default,
                SiteBoostFontV1::Sans,
                SiteBoostFontV1::Serif,
                SiteBoostFontV1::Mono,
                SiteBoostFontV1::Dyslexia,
            ] {
                let Some(css) = generate_boost_css(dark, font) else {
                    assert!(!dark && font == SiteBoostFontV1::Default);
                    continue;
                };
                assert!(!css.contains("url("));
                assert!(!css.contains("@import"));
                let validated = zephium_work_composition::page_assist::core::css::validate(&css)
                    .expect("boost CSS must pass validator");
                assert!(validated.rules >= 1);
                assert_eq!(
                    validated.dropped, 0,
                    "boost CSS should have 0 dropped declarations for dark={dark}, font={font:?}: {css}"
                );
            }
        }
    }

    #[test]
    fn boost_storage_roundtrips_and_resets() {
        let dir = tempfile::tempdir().unwrap();
        let store = zephium_store::SqliteStore::open(dir.path()).unwrap();
        let profile = zephium_core::ids::ProfileId::generate();
        let site = "example.com";

        assert_eq!(load_stored(&store, &profile, site), StoredBoost::default());

        let saved = StoredBoost {
            force_dark: true,
            font: SiteBoostFontV1::Dyslexia,
        };
        save_stored(&store, &profile, site, Some(saved));
        assert_eq!(load_stored(&store, &profile, site), saved);

        save_stored(&store, &profile, site, None);
        assert_eq!(load_stored(&store, &profile, site), StoredBoost::default());
    }
}
