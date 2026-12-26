//! Fork (T-948): the "Open in Glance" item of a page's native context menu.
//! WebView2 sends Alt-click on a link to its download path and never to the
//! new-window request, so the item is the way a link reaches Glance. It is a
//! custom item added after the runtime's menu was filtered, bound to the
//! document and link the menu was opened on.

/// The address Glance may preview: an ordinary, bounded web address. Anything
/// else (a script, a file, a bare string) never leaves the page's own menu.
#[cfg(any(target_os = "windows", test))]
pub(in crate::host) fn glance_link(url: &str) -> Option<String> {
    const MAX_LEN: usize = 8192;
    if url.len() > MAX_LEN || url.chars().any(char::is_control) {
        return None;
    }
    let parsed = url::Url::parse(url).ok()?;
    (matches!(parsed.scheme(), "http" | "https")
        && parsed.host_str().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none())
    .then(|| parsed.into())
}

#[cfg(target_os = "windows")]
pub(in crate::host) use windows::add_open_in_glance;
#[cfg(target_os = "windows")]
pub(crate) use windows::LABEL as OPEN_IN_GLANCE;

#[cfg(target_os = "windows")]
mod windows {
    use super::glance_link;
    use crate::navigation_epoch::NavigationEpochTracker;
    use std::rc::Rc;
    use webview2_com::CustomItemSelectedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use windows::core::{Interface, PCWSTR, PWSTR};
    use windows::Win32::System::Com::{CoTaskMemFree, IStream};

    /// The menu item's text. Native menus are drawn by the runtime, which
    /// has no catalog of ours, so this is the one English label.
    pub(crate) const LABEL: &str = "Open in Glance";

    /// Adds "Open in Glance" to the menu in `args` when it was opened on a
    /// link. `on_select` gets the link once the person chooses it, and only
    /// while the document the menu belongs to is still the current one.
    /// Every outcome is one diagnostics line with no address in it.
    pub(in crate::host) fn add_open_in_glance(
        controller: &ICoreWebView2Controller,
        args: &ICoreWebView2ContextMenuRequestedEventArgs,
        navigation: &NavigationEpochTracker,
        foreground: Rc<dyn Fn() -> bool>,
        on_select: Rc<dyn Fn(String)>,
    ) {
        let Some(activity) = navigation.activity_snapshot() else {
            return;
        };
        let Some(link) = link_under_menu(args) else {
            return;
        };
        let Some(link) = glance_link(&link) else {
            eprintln!("engine: glance menu skipped a link that is not a web address");
            return;
        };
        let added = (|| -> windows::core::Result<()> {
            let webview = unsafe { controller.CoreWebView2() }?;
            let environment: ICoreWebView2Environment9 = unsafe {
                webview
                    .cast::<ICoreWebView2_2>()?
                    .Environment()?
                    .cast::<ICoreWebView2Environment9>()?
            };
            let label: Vec<u16> = LABEL.encode_utf16().chain(Some(0)).collect();
            let item = unsafe {
                environment.CreateContextMenuItem(
                    PCWSTR(label.as_ptr()),
                    None::<&IStream>,
                    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                )
            }?;
            let navigation = navigation.clone();
            let mut token = 0_i64;
            unsafe {
                item.add_CustomItemSelected(
                    &CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                        if navigation.matches_activity(activity) && foreground() {
                            eprintln!("engine: glance requested from a link menu");
                            on_select(link.clone());
                        } else {
                            eprintln!("engine: glance menu choice dropped, the page moved on");
                        }
                        Ok(())
                    })),
                    &mut token,
                )
            }?;
            let items = unsafe { args.MenuItems() }?;
            let mut count = 0;
            unsafe { items.Count(&mut count) }?;
            let at = position_after_open_in_new_tab(&items, count).unwrap_or(0);
            unsafe { items.InsertValueAtIndex(at, &item) }
        })();
        match added {
            Ok(()) => eprintln!("engine: glance menu item added"),
            Err(_) => eprintln!("engine: glance menu item could not be added"),
        }
    }

    fn link_under_menu(args: &ICoreWebView2ContextMenuRequestedEventArgs) -> Option<String> {
        let target = unsafe { args.ContextMenuTarget() }.ok()?;
        let mut has_link = windows::core::BOOL::default();
        unsafe { target.HasLinkUri(&mut has_link) }.ok()?;
        if !has_link.as_bool() {
            return None;
        }
        let mut uri = PWSTR::null();
        unsafe { target.LinkUri(&mut uri) }.ok()?;
        let text = (!uri.is_null())
            .then(|| {
                (0..=8200)
                    .find(|offset| unsafe { *uri.0.add(*offset) } == 0)
                    .and_then(|len| {
                        String::from_utf16(unsafe { std::slice::from_raw_parts(uri.0, len) }).ok()
                    })
            })
            .flatten();
        unsafe { CoTaskMemFree(Some(uri.0.cast())) };
        text
    }

    /// The slot after the runtime's own "open link in new tab", so the new
    /// item stands with the other ways to open the link.
    fn position_after_open_in_new_tab(
        items: &ICoreWebView2ContextMenuItemCollection,
        count: u32,
    ) -> Option<u32> {
        for index in 0..count.min(64) {
            let item = unsafe { items.GetValueAtIndex(index) }.ok()?;
            let mut name = PWSTR::null();
            if unsafe { item.Name(&mut name) }.is_err() {
                continue;
            }
            let found = !name.is_null()
                && (0..=128)
                    .find(|offset| unsafe { *name.0.add(*offset) } == 0)
                    .and_then(|len| {
                        String::from_utf16(unsafe { std::slice::from_raw_parts(name.0, len) }).ok()
                    })
                    .is_some_and(|text| text == "openLinkInNewTab");
            unsafe { CoTaskMemFree(Some(name.0.cast())) };
            if found {
                return Some(index + 1);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::glance_link;

    #[test]
    fn only_bounded_web_addresses_reach_glance() {
        assert_eq!(
            glance_link("https://example.com/a?b=1").as_deref(),
            Some("https://example.com/a?b=1")
        );
        assert!(glance_link("http://example.com").is_some());
        for refused in [
            "javascript:alert(1)",
            "file:///c:/secret.txt",
            "chrome-extension://abc/page.html",
            "about:blank",
            "https://user:pass@example.com/",
            "https://example.com/\u{7}",
            "not a url",
            "",
        ] {
            assert!(glance_link(refused).is_none(), "{refused}");
        }
        let long = format!("https://example.com/{}", "a".repeat(9000));
        assert!(glance_link(&long).is_none());
    }
}
