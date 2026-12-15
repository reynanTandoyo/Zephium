//! Fork (T-999): the page items of a page's native macOS WebKit right-click menu.

#[cfg(target_os = "macos")]
use crate::host::page_menu::{plan_page_menu, PlannedRow};
#[cfg(target_os = "macos")]
use crate::navigation_epoch::NavigationEpochTracker;
#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly};
#[cfg(target_os = "macos")]
use objc2_app_kit::{
    NSEvent, NSEventModifierFlags, NSMenu, NSMenuItem, NSUserInterfaceItemIdentification,
};
#[cfg(target_os = "macos")]
use objc2_foundation::NSString;
#[cfg(target_os = "macos")]
use std::cell::RefCell;
#[cfg(target_os = "macos")]
use std::rc::Rc;
#[cfg(target_os = "macos")]
use zephium_core::accelerator::{Accelerator, Platform};
#[cfg(target_os = "macos")]
use zephium_core::ports::engine::PageMenuEntry;

fn native_name(identifier: &str) -> &'static str {
    match identifier {
        "WKMenuItemIdentifierGoBack" => "back",
        "WKMenuItemIdentifierGoForward" => "forward",
        "WKMenuItemIdentifierReload" => "reload",
        "WKMenuItemIdentifierInspectElement" => "inspectElement",
        _ => "other",
    }
}

fn plain_page(identifiers: &[&str]) -> bool {
    let has_nav = identifiers.iter().any(|id| {
        matches!(
            *id,
            "WKMenuItemIdentifierGoBack"
                | "WKMenuItemIdentifierGoForward"
                | "WKMenuItemIdentifierReload"
        )
    });
    if !has_nav {
        return false;
    }
    !identifiers.iter().any(|id| {
        matches!(
            *id,
            "WKMenuItemIdentifierOpenLink"
                | "WKMenuItemIdentifierOpenLinkInNewWindow"
                | "WKMenuItemIdentifierDownloadLinkedFile"
                | "WKMenuItemIdentifierCopyLink"
                | "WKMenuItemIdentifierCopy"
                | "WKMenuItemIdentifierCut"
                | "WKMenuItemIdentifierPaste"
                | "WKMenuItemIdentifierCopyImage"
                | "WKMenuItemIdentifierDownloadImage"
                | "WKMenuItemIdentifierOpenImageInNewWindow"
                | "WKMenuItemIdentifierDownloadMedia"
                | "WKMenuItemIdentifierShowHideMediaControls"
                | "WKMenuItemIdentifierToggleFullScreen"
                | "WKMenuItemIdentifierLookUp"
                | "WKMenuItemIdentifierSearchWeb"
        )
    })
}

#[cfg(target_os = "macos")]
struct PageMenuTargetIvars {
    commands: Vec<String>,
    on_select: Rc<dyn Fn(String)>,
}

#[cfg(target_os = "macos")]
objc2::define_class!(
    #[unsafe(super(objc2::runtime::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ZephiumPageMenuTarget"]
    #[ivars = PageMenuTargetIvars]
    struct PageMenuTarget;

    impl PageMenuTarget {
        #[unsafe(method(choosePageMenuItem:))]
        fn choose(&self, item: &NSMenuItem) {
            if !item.isEnabled() {
                return;
            }
            let Ok(index) = usize::try_from(item.tag()) else {
                return;
            };
            if let Some(command) = self.ivars().commands.get(index) {
                (self.ivars().on_select)(command.clone());
            }
        }
    }
);

#[cfg(target_os = "macos")]
thread_local! {
    static LAST_PAGE_MENU_TARGET: RefCell<Option<Retained<PageMenuTarget>>> =
        const { RefCell::new(None) };
}

#[cfg(target_os = "macos")]
fn mac_key_equivalent(accelerator: Option<&str>) -> (String, Option<NSEventModifierFlags>) {
    let Some(acc) = accelerator.and_then(|text| Accelerator::parse(text, Platform::Mac)) else {
        return (String::new(), None);
    };
    let Some(ch) = acc.key.character() else {
        return (String::new(), None);
    };
    let mut mask = NSEventModifierFlags::empty();
    if acc.meta {
        mask |= NSEventModifierFlags::Command;
    }
    if acc.ctrl {
        mask |= NSEventModifierFlags::Control;
    }
    if acc.alt {
        mask |= NSEventModifierFlags::Option;
    }
    if acc.shift {
        mask |= NSEventModifierFlags::Shift;
    }
    (ch.to_string(), Some(mask))
}

#[cfg(target_os = "macos")]
pub(in crate::host) fn page_menu_handler(
    entries: Rc<RefCell<Vec<PageMenuEntry>>>,
    navigation: NavigationEpochTracker,
    can_go_forward: impl Fn() -> bool + 'static,
    on_select: Rc<dyn Fn(String)>,
) -> impl Fn(&NSEvent, Option<Retained<NSMenu>>) -> Option<Retained<NSMenu>> {
    move |_event, default_menu| {
        let Some(menu) = default_menu else {
            return None;
        };
        let entries_snapshot = entries.borrow().clone();
        if entries_snapshot.is_empty() {
            return Some(menu);
        }
        let Some(activity) = navigation.activity_snapshot() else {
            return Some(menu);
        };
        let native_items: Vec<Retained<NSMenuItem>> = menu.itemArray().iter().collect();
        let identifiers: Vec<String> = native_items
            .iter()
            .map(|item| {
                item.identifier()
                    .map(|id| id.to_string())
                    .unwrap_or_default()
            })
            .collect();
        let id_strs: Vec<&str> = identifiers.iter().map(String::as_str).collect();
        if !plain_page(&id_strs) {
            return Some(menu);
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return Some(menu);
        };

        let names: Vec<&str> = id_strs.iter().map(|id| native_name(id)).collect();
        let plan = plan_page_menu(&names, &entries_snapshot);

        let nav = navigation.clone();
        let select = Rc::clone(&on_select);
        let target_callback: Rc<dyn Fn(String)> = Rc::new(move |command| {
            if nav.matches_activity(activity) {
                crate::diagnostics::note(format_args!("engine: page menu chose {command}"));
                select(command);
            } else {
                crate::diagnostics::note(format_args!(
                    "engine: page menu choice dropped, the page moved on"
                ));
            }
        });
        let commands: Vec<String> = entries_snapshot
            .iter()
            .map(|entry| entry.command.clone())
            .collect();
        let target = PageMenuTarget::alloc(mtm).set_ivars(PageMenuTargetIvars {
            commands,
            on_select: target_callback,
        });
        // SAFETY: the target was allocated on the main thread and its Rust
        // ivars were set before calling NSObject's initializer.
        let target: Retained<PageMenuTarget> = unsafe { objc2::msg_send![super(target), init] };

        let new_menu = NSMenu::new(mtm);
        new_menu.setAutoenablesItems(false);
        let forward_enabled = can_go_forward();

        for row in plan {
            match row {
                PlannedRow::Native(idx) => {
                    let item = &native_items[idx];
                    menu.removeItem(item);
                    new_menu.addItem(item);
                }
                PlannedRow::Separator => {
                    new_menu.addItem(&NSMenuItem::separatorItem(mtm));
                }
                PlannedRow::Custom(idx) => {
                    let entry = &entries_snapshot[idx];
                    let (key_equiv, modifier_mask) =
                        mac_key_equivalent(entry.accelerator.as_deref());
                    // SAFETY: the selector takes the NSMenuItem sender. The
                    // target stays retained in LAST_PAGE_MENU_TARGET.
                    let item = unsafe {
                        let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                            NSMenuItem::alloc(mtm),
                            &NSString::from_str(&entry.label),
                            Some(objc2::sel!(choosePageMenuItem:)),
                            &NSString::from_str(&key_equiv),
                        );
                        item.setTarget(Some(&target));
                        item
                    };
                    if let Some(mask) = modifier_mask {
                        item.setKeyEquivalentModifierMask(mask);
                    }
                    item.setTag(idx as isize);
                    if entry.command == "nav.forward" {
                        item.setEnabled(forward_enabled);
                    }
                    new_menu.addItem(&item);
                }
            }
        }

        LAST_PAGE_MENU_TARGET.with(|slot| {
            *slot.borrow_mut() = Some(target);
        });
        crate::diagnostics::note(format_args!("engine: page menu items added"));
        Some(new_menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_name_maps_webkit_identifiers() {
        assert_eq!(native_name("WKMenuItemIdentifierGoBack"), "back");
        assert_eq!(native_name("WKMenuItemIdentifierGoForward"), "forward");
        assert_eq!(native_name("WKMenuItemIdentifierReload"), "reload");
        assert_eq!(
            native_name("WKMenuItemIdentifierInspectElement"),
            "inspectElement"
        );
        assert_eq!(native_name("WKMenuItemIdentifierCopy"), "other");
        assert_eq!(native_name(""), "other");
    }

    #[test]
    fn plain_page_requires_nav_and_rejects_non_page_items() {
        assert!(plain_page(&[
            "WKMenuItemIdentifierGoBack",
            "WKMenuItemIdentifierReload",
            "WKMenuItemIdentifierInspectElement",
        ]));
        assert!(plain_page(&["WKMenuItemIdentifierGoForward"]));
        assert!(plain_page(&["WKMenuItemIdentifierReload"]));
        assert!(!plain_page(&[]));
        assert!(!plain_page(&["WKMenuItemIdentifierInspectElement"]));

        for forbidden in [
            "WKMenuItemIdentifierOpenLink",
            "WKMenuItemIdentifierOpenLinkInNewWindow",
            "WKMenuItemIdentifierDownloadLinkedFile",
            "WKMenuItemIdentifierCopyLink",
            "WKMenuItemIdentifierCopy",
            "WKMenuItemIdentifierCut",
            "WKMenuItemIdentifierPaste",
            "WKMenuItemIdentifierCopyImage",
            "WKMenuItemIdentifierDownloadImage",
            "WKMenuItemIdentifierOpenImageInNewWindow",
            "WKMenuItemIdentifierDownloadMedia",
            "WKMenuItemIdentifierShowHideMediaControls",
            "WKMenuItemIdentifierToggleFullScreen",
            "WKMenuItemIdentifierLookUp",
            "WKMenuItemIdentifierSearchWeb",
        ] {
            assert!(
                !plain_page(&["WKMenuItemIdentifierReload", forbidden]),
                "{forbidden} must not be treated as a plain page"
            );
        }
    }
}
