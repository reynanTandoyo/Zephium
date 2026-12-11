//! Fork (T-768): which document asked WebView2 for an application link, and
//! whether the person's own gesture started it.
//!
//! A link clicked in the tab's own document is a top-level navigation. Wry's
//! navigation callback refuses it without seeing WebView2's gesture flag, and
//! a refused top-level navigation never reaches `LaunchingExternalUriScheme`,
//! so the request has to be read from `NavigationStarting` itself.

/// Who asked to open an application link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalUriSource<'a> {
    /// The tab's own top-level document navigated to the link.
    TopDocument,
    /// WebView2's `InitiatingOrigin` for the frame that asked; None when it
    /// is empty or unreadable.
    Origin(Option<&'a str>),
}

/// The application link a top-level navigation asks for, with whether
/// WebView2 says the person's gesture started it. Anything that is not an
/// application link, or an address that could not be read, is not one.
pub(super) fn top_level_app_link(
    uri: Option<String>,
    user_initiated: bool,
) -> Option<(String, bool)> {
    uri.filter(|uri| zephium_core::navigation::external_app_link(uri).is_some())
        .map(|uri| (uri, user_initiated))
}

#[cfg(test)]
mod tests {
    use super::top_level_app_link;

    #[test]
    fn a_clicked_top_level_mailto_keeps_the_gesture() {
        assert_eq!(
            top_level_app_link(Some("mailto:a@example.com?subject=Hi".into()), true),
            Some(("mailto:a@example.com?subject=Hi".into(), true))
        );
    }

    #[test]
    fn a_script_started_top_level_mailto_has_no_gesture() {
        assert_eq!(
            top_level_app_link(Some("mailto:a@example.com".into()), false),
            Some(("mailto:a@example.com".into(), false))
        );
    }

    #[test]
    fn page_loads_and_unreadable_addresses_are_not_app_links() {
        for uri in [
            "https://www.rfc-editor.org/contact",
            "about:blank",
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
            "zephium://settings",
            "not a url",
            "",
        ] {
            assert_eq!(top_level_app_link(Some(uri.into()), true), None, "{uri}");
        }
        assert_eq!(top_level_app_link(None, true), None);
    }
}
