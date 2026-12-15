//! Fork (T-985): the page items of a page's native WebView2 menu.
//! Custom items added after the runtime's menu was filtered, bound to the
//! document the menu was opened on.

use crate::host::page_menu::{plan_page_menu, windows_label, PlannedRow};
use crate::navigation_epoch::NavigationEpochTracker;
use std::rc::Rc;
use webview2_com::CustomItemSelectedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::System::Com::{CoTaskMemFree, IStream};
use zephium_core::ports::engine::PageMenuEntry;

const MAX_NATIVE_ITEMS: u32 = 64;

pub(in crate::host) fn add_page_items(
    controller: &ICoreWebView2Controller,
    args: &ICoreWebView2ContextMenuRequestedEventArgs,
    navigation: &NavigationEpochTracker,
    entries: &[PageMenuEntry],
    foreground: Rc<dyn Fn() -> bool>,
    on_select: Rc<dyn Fn(String)>,
) {
    if entries.is_empty() {
        return;
    }
    let Some(activity) = navigation.activity_snapshot() else {
        return;
    };
    if !is_plain_page_target(args) {
        return;
    }

    let Ok(items) = (unsafe { args.MenuItems() }) else {
        return;
    };
    let mut count = 0_u32;
    if unsafe { items.Count(&mut count) }.is_err() || count > MAX_NATIVE_ITEMS {
        return;
    }

    let mut native_items = Vec::with_capacity(count as usize);
    let mut native_names = Vec::with_capacity(count as usize);
    for index in 0..count {
        let Ok(item) = (unsafe { items.GetValueAtIndex(index) }) else {
            return;
        };
        let name = read_item_name(&item).unwrap_or_default();
        native_items.push(item);
        native_names.push(name);
    }

    let names_as_str: Vec<&str> = native_names.iter().map(String::as_str).collect();
    let plan = plan_page_menu(&names_as_str, entries);

    let planned_items = (|| -> windows::core::Result<Vec<ICoreWebView2ContextMenuItem>> {
        let webview = unsafe { controller.CoreWebView2() }?;
        let environment: ICoreWebView2Environment9 = unsafe {
            webview
                .cast::<ICoreWebView2_2>()?
                .Environment()?
                .cast::<ICoreWebView2Environment9>()?
        };
        let mut can_go_forward = windows::core::BOOL::default();
        unsafe { webview.CanGoForward(&mut can_go_forward) }?;

        let empty = [0_u16];
        let mut built = Vec::with_capacity(plan.len());
        for row in plan {
            match row {
                PlannedRow::Native(idx) => {
                    built.push(native_items[idx].clone());
                }
                PlannedRow::Separator => {
                    let sep = unsafe {
                        environment.CreateContextMenuItem(
                            PCWSTR(empty.as_ptr()),
                            None::<&IStream>,
                            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
                        )
                    }?;
                    built.push(sep);
                }
                PlannedRow::Custom(idx) => {
                    let entry = &entries[idx];
                    let label: Vec<u16> = windows_label(&entry.label, entry.accelerator.as_deref())
                        .encode_utf16()
                        .chain(Some(0))
                        .collect();
                    let item = unsafe {
                        environment.CreateContextMenuItem(
                            PCWSTR(label.as_ptr()),
                            None::<&IStream>,
                            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                        )
                    }?;
                    if entry.command == "nav.forward" {
                        unsafe { item.SetIsEnabled(can_go_forward.as_bool()) }?;
                    }
                    let navigation = navigation.clone();
                    let foreground = Rc::clone(&foreground);
                    let on_select = Rc::clone(&on_select);
                    let command = entry.command.clone();
                    let mut token = 0_i64;
                    unsafe {
                        item.add_CustomItemSelected(
                            &CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                                if navigation.matches_activity(activity) && foreground() {
                                    crate::diagnostics::note(format_args!(
                                        "engine: page menu chose {command}"
                                    ));
                                    on_select(command.clone());
                                } else {
                                    crate::diagnostics::note(format_args!(
                                        "engine: page menu choice dropped, the page moved on"
                                    ));
                                }
                                Ok(())
                            })),
                            &mut token,
                        )
                    }?;
                    built.push(item);
                }
            }
        }
        Ok(built)
    })();

    let Ok(planned_items) = planned_items else {
        crate::diagnostics::note(format_args!("engine: page menu items could not be added"));
        return;
    };

    let applied = (|| -> windows::core::Result<()> {
        for index in (0..count).rev() {
            unsafe { items.RemoveValueAtIndex(index) }?;
        }
        for (position, item) in planned_items.iter().enumerate() {
            unsafe { items.InsertValueAtIndex(position as u32, item) }?;
        }
        Ok(())
    })();

    match applied {
        Ok(()) => crate::diagnostics::note(format_args!("engine: page menu items added")),
        Err(_) => {
            crate::diagnostics::note(format_args!("engine: page menu items could not be added"))
        }
    }
}

fn is_plain_page_target(args: &ICoreWebView2ContextMenuRequestedEventArgs) -> bool {
    let Ok(target) = (unsafe { args.ContextMenuTarget() }) else {
        return false;
    };
    let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
    if unsafe { target.Kind(&mut kind) }.is_err()
        || kind != COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE
    {
        return false;
    }
    let mut has_link = windows::core::BOOL::default();
    let mut has_selection = windows::core::BOOL::default();
    let mut is_editable = windows::core::BOOL::default();
    if unsafe { target.HasLinkUri(&mut has_link) }.is_err()
        || unsafe { target.HasSelection(&mut has_selection) }.is_err()
        || unsafe { target.IsEditable(&mut is_editable) }.is_err()
    {
        return false;
    }
    !has_link.as_bool() && !has_selection.as_bool() && !is_editable.as_bool()
}

fn read_item_name(item: &ICoreWebView2ContextMenuItem) -> Option<String> {
    let mut name = PWSTR::null();
    if unsafe { item.Name(&mut name) }.is_err() {
        return None;
    }
    let text = (!name.is_null())
        .then(|| {
            (0..=128)
                .find(|offset| unsafe { *name.0.add(*offset) } == 0)
                .and_then(|len| {
                    String::from_utf16(unsafe { std::slice::from_raw_parts(name.0, len) }).ok()
                })
        })
        .flatten();
    unsafe { CoTaskMemFree(Some(name.0.cast())) };
    text
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_context_menu_handler_filters_before_adding_page_items_and_emits_shortcut() {
        let source = include_str!("../construction.rs");
        let start = source
            .find("with_native_context_menu_handler")
            .expect("with_native_context_menu_handler must exist in construction.rs");
        let tail = &source[start..];
        let end = tail
            .find("with_native_resource_save_handler")
            .expect("with_native_resource_save_handler must follow context menu handler");
        let block = &tail[..end];

        let filter_pos = block
            .find("filter_windows_context_menu")
            .expect("handler must call filter_windows_context_menu");
        let add_pos = block
            .find("add_page_items")
            .expect("handler must call add_page_items");
        assert!(
            filter_pos < add_pos,
            "filter_windows_context_menu must run before add_page_items"
        );
        assert!(
            block.contains("EngineEvent::ShortcutPressed"),
            "handler must emit EngineEvent::ShortcutPressed"
        );
    }
}
