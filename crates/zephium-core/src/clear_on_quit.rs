//! Fork (T-956): per-profile clear-on-quit configuration and validation.

use std::collections::BTreeMap;

use crate::ids::ProfileId;

pub const MAX_CLEAR_ON_QUIT_BYTES: usize = 16_384;
pub const MAX_CLEAR_ON_QUIT_PROFILES: usize = 32;
pub const MAX_CLEAR_ON_QUIT_SITES: usize = 64;

pub const ALLOWED_KINDS: &[&str] = &["cookies", "history", "cache", "site-data", "downloads"];

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClearOnQuitRule {
    #[serde(default)]
    pub kinds: Vec<String>,
    #[serde(default)]
    pub sites: Vec<String>,
}

impl ClearOnQuitRule {
    pub fn is_active(&self) -> bool {
        !self.kinds.is_empty() || !self.sites.is_empty()
    }

    pub fn has_kind(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k == kind)
    }
}

/// Parse and validate a `privacy.clear-on-quit` preference value.
///
/// An empty string means disabled (empty map). Otherwise it must be a bounded
/// JSON object mapping `ProfileId` ULID strings to
/// `{ "kinds": [...], "sites": [...] }`.
pub fn parse_clear_on_quit(value: &str) -> Option<BTreeMap<ProfileId, ClearOnQuitRule>> {
    if value.is_empty() {
        return Some(BTreeMap::new());
    }
    if value.len() > MAX_CLEAR_ON_QUIT_BYTES {
        return None;
    }
    let raw: BTreeMap<String, ClearOnQuitRule> = serde_json::from_str(value).ok()?;
    if raw.len() > MAX_CLEAR_ON_QUIT_PROFILES {
        return None;
    }
    let mut parsed = BTreeMap::new();
    for (profile_key, rule) in raw {
        let id = ProfileId::parse(&profile_key)?;
        if profile_key != id.to_string() {
            return None;
        }
        if rule.kinds.len() > ALLOWED_KINDS.len() || rule.sites.len() > MAX_CLEAR_ON_QUIT_SITES {
            return None;
        }
        for (idx, kind) in rule.kinds.iter().enumerate() {
            if !ALLOWED_KINDS.contains(&kind.as_str()) || rule.kinds[..idx].contains(kind) {
                return None;
            }
        }
        for (idx, site) in rule.sites.iter().enumerate() {
            if crate::time::normalize_site(site).as_deref() != Some(site.as_str())
                || rule.sites[..idx].contains(site)
            {
                return None;
            }
        }
        parsed.insert(id, rule);
    }
    Some(parsed)
}

pub fn clear_on_quit_allowed(value: &str) -> bool {
    parse_clear_on_quit(value).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_on_quit_accepts_empty_and_valid_rules() {
        assert!(clear_on_quit_allowed(""));
        let id = ProfileId::generate();
        let raw = format!(
            r#"{{"{}":{{"kinds":["cookies","history"],"sites":["example.com"]}}}}"#,
            id
        );
        let parsed = parse_clear_on_quit(&raw).expect("valid rule");
        let rule = parsed.get(&id).expect("profile");
        assert!(rule.is_active());
        assert!(rule.has_kind("cookies"));
        assert!(rule.has_kind("history"));
        assert!(!rule.has_kind("cache"));
        assert_eq!(rule.sites, vec!["example.com"]);
    }

    #[test]
    fn clear_on_quit_rejects_invalid_shapes_and_bounds() {
        let id = ProfileId::generate();
        // Unknown kind
        assert!(!clear_on_quit_allowed(&format!(
            r#"{{"{}":{{"kinds":["passwords"],"sites":[]}}}}"#,
            id
        )));
        // Duplicate kind
        assert!(!clear_on_quit_allowed(&format!(
            r#"{{"{}":{{"kinds":["cookies","cookies"],"sites":[]}}}}"#,
            id
        )));
        // Bad profile key
        assert!(!clear_on_quit_allowed(
            r#"{"0":{"kinds":["cookies"],"sites":[]}}"#
        ));
        assert!(!clear_on_quit_allowed(
            r#"{"abc":{"kinds":["cookies"],"sites":[]}}"#
        ));
        // Unnormalized or duplicate site
        assert!(!clear_on_quit_allowed(&format!(
            r#"{{"{}":{{"kinds":[],"sites":["HTTPS://Example.com"]}}}}"#,
            id
        )));
        assert!(!clear_on_quit_allowed(&format!(
            r#"{{"{}":{{"kinds":[],"sites":["example.com","example.com"]}}}}"#,
            id
        )));
        // Unknown field
        assert!(!clear_on_quit_allowed(&format!(
            r#"{{"{}":{{"kinds":[],"sites":[],"extra":1}}}}"#,
            id
        )));
    }
}
