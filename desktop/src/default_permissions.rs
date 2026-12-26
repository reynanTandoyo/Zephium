//! Fork (T-1242): hands the default permissions of Settings > Websites to the
//! engine, at the start and at every change.

use zephium_engine::{default_permission_names, set_default_permission, DefaultPermission};

const PREFIX: &str = "permissions.default.";

fn choice(value: Option<&str>) -> DefaultPermission {
    match value {
        Some("allow") => DefaultPermission::Allow,
        Some("never") => DefaultPermission::Never,
        _ => DefaultPermission::Ask,
    }
}

/// Reads every stored default.
pub(crate) fn load(stored: impl Fn(&str) -> Option<String>) {
    for name in default_permission_names() {
        set_default_permission(name, choice(stored(&format!("{PREFIX}{name}")).as_deref()));
    }
}

/// Takes over a changed setting; any other key is not for here.
pub(crate) fn changed(key: &str, value: &str) {
    if let Some(name) = key.strip_prefix(PREFIX) {
        set_default_permission(name, choice(Some(value)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_choice_asks() {
        assert_eq!(choice(Some("allow")), DefaultPermission::Allow);
        assert_eq!(choice(Some("never")), DefaultPermission::Never);
        for other in [None, Some("ask"), Some(""), Some("ALLOW")] {
            assert_eq!(choice(other), DefaultPermission::Ask);
        }
    }

    #[test]
    fn every_engine_kind_has_a_setting() {
        for name in default_permission_names() {
            let key = format!("{PREFIX}{name}");
            assert!(
                zephium_core::preferences::value_allowed(&key, "never"),
                "{key}"
            );
        }
    }
}
