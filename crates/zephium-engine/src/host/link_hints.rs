//! Fork (T-958): keyboard link hints. A chrome command runs one script in the
//! page in front (`link_hints.js`): it shows letters on the links and buttons
//! in view and removes itself when one is typed, on Escape, or on any other
//! key. It runs only on demand and has no channel back to the browser. A
//! page that blocks script evaluation simply shows nothing.

use zephium_core::ids::ItemId;

use super::EngineHost;

pub(super) const LINK_HINTS_JS: &str = include_str!("link_hints.js");

impl EngineHost {
    pub(crate) fn link_hints(&self, id: ItemId) {
        let Some(view) = self.views.get(&id) else {
            eprintln!("link hints: no view for the tab");
            return;
        };
        match view.evaluate_script(LINK_HINTS_JS) {
            Ok(()) => eprintln!("link hints: script started"),
            Err(_) => eprintln!("link hints: the page refused the script"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LINK_HINTS_JS;

    #[test]
    fn the_script_ends_itself_and_has_no_channel_out() {
        assert!(LINK_HINTS_JS.contains("function stop()"));
        for forbidden in [
            "fetch(",
            "XMLHttpRequest",
            "postMessage",
            "sendBeacon",
            "ipc",
        ] {
            assert!(!LINK_HINTS_JS.contains(forbidden), "{forbidden}");
        }
    }

    #[test]
    fn the_script_is_a_single_self_contained_expression() {
        assert!(LINK_HINTS_JS.trim_start().starts_with("// Fork"));
        assert!(LINK_HINTS_JS.trim_end().ends_with("})();"));
        assert!(!LINK_HINTS_JS.contains("__MAX__"));
    }
}
