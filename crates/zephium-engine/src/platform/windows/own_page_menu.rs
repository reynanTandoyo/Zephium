//! Fork (T-1249): holds a page's native menu open while the interface shows it.
use std::cell::{Cell, RefCell};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::System::Com::{CoTaskMemFree, IStream, STREAM_SEEK_SET};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GA_ROOT};
use zephium_core::ports::engine::PageMenuEntry;

use crate::navigation_epoch::{NavigationActivity, NavigationEpochTracker};
use crate::own_page_menu::{
    icon_address, plain_label, PageMenu, PageMenuAnswer, PageMenuCallback, PageMenuRow,
    PageMenuRowKind, MAX_DEPTH, MAX_ICON_BYTES, MAX_ROWS,
};

/// The menu that is open. Its deferral is completed exactly once, by whatever
/// ends it; `Drop` is the last of these.
struct Held {
    menu: u32,
    args: ICoreWebView2ContextMenuRequestedEventArgs,
    deferral: Option<ICoreWebView2Deferral>,
    controller: ICoreWebView2Controller,
    /// The command of each row that can be chosen.
    commands: Vec<Option<i32>>,
    navigation: NavigationEpochTracker,
    activity: NavigationActivity,
    taken: bool,
}

impl Held {
    fn complete(&mut self) {
        if let Some(deferral) = self.deferral.take() {
            // SAFETY: the deferral belongs to this thread's live request.
            let _ = unsafe { deferral.Complete() };
        }
    }

    fn focus_page(&self) {
        // SAFETY: called on the controller's UI thread.
        let _ = unsafe {
            self.controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
        };
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.complete();
    }
}

thread_local! {
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    static LISTENER: RefCell<Option<PageMenuCallback>> = const { RefCell::new(None) };
    static LAST: Cell<u32> = const { Cell::new(0) };
}

/// Who shows the menus from now on.
pub(crate) fn listen(callback: PageMenuCallback) {
    LISTENER.with(|slot| *slot.borrow_mut() = Some(callback));
}

fn note(fact: std::fmt::Arguments<'_>) {
    crate::diagnostics::note(format_args!("engine: own page menu {fact}"));
}

/// Offers the finished native menu to the interface. True when it is held and
/// the runtime must show none; false leaves everything as it is.
pub(crate) fn offer(
    controller: &ICoreWebView2Controller,
    args: &ICoreWebView2ContextMenuRequestedEventArgs,
    navigation: &NavigationEpochTracker,
    main_window: isize,
    entries: &[PageMenuEntry],
) -> bool {
    let Some(listener) = LISTENER.with(|slot| slot.borrow().clone()) else {
        return false;
    };
    let Some(activity) = navigation.activity_snapshot() else {
        return false;
    };
    // Popup windows and cards have no interface that could draw it.
    let Some((x, y)) = window_point(controller, args, main_window) else {
        return false;
    };
    let mut rows = Vec::new();
    let mut commands = Vec::new();
    // SAFETY: the request and its items are live on this UI thread.
    let read = unsafe { args.MenuItems() }
        .ok()
        .and_then(|items| read_rows(&items, 0, entries, &mut rows, &mut commands));
    if read.is_none() || rows.is_empty() {
        note(format_args!("left to the runtime rows={}", rows.len()));
        return false;
    }
    let Ok(deferral) = (unsafe { args.GetDeferral() }) else {
        return false;
    };
    let menu = LAST.with(|last| {
        last.set(last.get().wrapping_add(1));
        last.get()
    });
    let count = rows.len();
    let before = HELD.with(|held| {
        held.borrow_mut().replace(Held {
            menu,
            args: args.clone(),
            deferral: Some(deferral),
            controller: controller.clone(),
            commands,
            navigation: navigation.clone(),
            activity,
            taken: false,
        })
    });
    drop(before);
    note(format_args!("offered rows={count}"));
    listener(PageMenu { menu, x, y, rows });
    true
}

/// Ends or confirms menu `menu`; an answer for any other menu does nothing.
pub(crate) fn answer(menu: u32, answer: PageMenuAnswer) {
    let held = HELD.with(|slot| {
        let mut slot = slot.borrow_mut();
        let current = slot.as_mut().filter(|held| held.menu == menu)?;
        match answer {
            PageMenuAnswer::Taken => {
                current.taken = true;
                None
            }
            PageMenuAnswer::Late if current.taken => None,
            _ => slot.take(),
        }
    });
    let Some(mut held) = held else {
        return;
    };
    match answer {
        PageMenuAnswer::Row(row) => {
            let command = held.commands.get(usize::from(row)).copied().flatten();
            let current = held.navigation.matches_activity(held.activity);
            // The page has the keyboard again before its command runs: Paste
            // and Undo work on the field that had it.
            held.focus_page();
            let chosen = command.filter(|_| current).is_some_and(|command| {
                // SAFETY: the held request is live until its deferral completes.
                unsafe { held.args.SetSelectedCommandId(command) }.is_ok()
            });
            note(format_args!("chosen ran={chosen}"));
        }
        PageMenuAnswer::Closed { back } => {
            if back {
                held.focus_page();
            }
        }
        PageMenuAnswer::Late => {
            // Nobody drew it: the runtime's own menu opens after all.
            let _ = unsafe { held.args.SetHandled(false) };
            note(format_args!("not taken, the runtime shows its own"));
        }
        PageMenuAnswer::Taken => {}
    }
    held.complete();
}

/// The request's point in the main window, in logical pixels.
fn window_point(
    controller: &ICoreWebView2Controller,
    args: &ICoreWebView2ContextMenuRequestedEventArgs,
    main_window: isize,
) -> Option<(f64, f64)> {
    let mut point = POINT::default();
    let mut bounds = RECT::default();
    let mut parent = HWND::default();
    // SAFETY: plain queries of live objects on their UI thread.
    unsafe {
        args.Location(&mut point).ok()?;
        controller.Bounds(&mut bounds).ok()?;
        controller.ParentWindow(&mut parent).ok()?;
        let root = GetAncestor(parent, GA_ROOT);
        let main = GetAncestor(HWND(main_window as *mut _), GA_ROOT);
        if root.is_invalid() || root != main {
            return None;
        }
        point.x += bounds.left;
        point.y += bounds.top;
        if !ClientToScreen(parent, &mut point).as_bool()
            || !ScreenToClient(root, &mut point).as_bool()
        {
            return None;
        }
        let scale = f64::from(GetDpiForWindow(root).max(96)) / 96.0;
        Some((f64::from(point.x) / scale, f64::from(point.y) / scale))
    }
}

/// Text the runtime handed over, bounded and freed.
fn take_text(value: PWSTR) -> Option<String> {
    const MOST: usize = 2_048;
    if value.is_null() {
        return None;
    }
    // SAFETY: the runtime returns a terminated string that the caller frees.
    unsafe {
        let len = (0..MOST).find(|at| *value.0.add(*at) == 0).unwrap_or(MOST);
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(value.0, len));
        CoTaskMemFree(Some(value.0.cast()));
        Some(text)
    }
}

fn read_icon(stream: &IStream) -> Option<String> {
    let mut file = vec![0_u8; MAX_ICON_BYTES + 1];
    let mut filled = 0;
    // SAFETY: reads into the owned buffer, never past its end.
    unsafe {
        stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
        while filled < file.len() {
            let mut read = 0;
            let room = (file.len() - filled) as u32;
            let status = stream.Read(file[filled..].as_mut_ptr().cast(), room, Some(&mut read));
            if status.is_err() || read == 0 {
                break;
            }
            filled += read as usize;
        }
    }
    icon_address(&file[..filled])
}

/// Reads `items` and what is under them. `None` when a row cannot be carried
/// over: then the whole menu stays native.
fn read_rows(
    items: &ICoreWebView2ContextMenuItemCollection,
    depth: u8,
    entries: &[PageMenuEntry],
    rows: &mut Vec<PageMenuRow>,
    commands: &mut Vec<Option<i32>>,
) -> Option<()> {
    let mut count = 0;
    // SAFETY: the collection and its items are live on this UI thread, and
    // every text they return is freed by `take_text`.
    unsafe {
        items.Count(&mut count).ok()?;
        for index in 0..count {
            if rows.len() >= MAX_ROWS || depth > MAX_DEPTH {
                return None;
            }
            let item = items.GetValueAtIndex(index).ok()?;
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
            item.Kind(&mut kind).ok()?;
            let kind = match kind {
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND => PageMenuRowKind::Command,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX => PageMenuRowKind::Check,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO => PageMenuRowKind::Radio,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR => PageMenuRowKind::Separator,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU => PageMenuRowKind::Submenu,
                _ => return None,
            };
            let (mut name, mut label, mut hint) = (PWSTR::null(), PWSTR::null(), PWSTR::null());
            let (mut enabled, mut checked) = (BOOL::default(), BOOL::default());
            let mut command = -1;
            let _ = item.Name(&mut name);
            let _ = item.Label(&mut label);
            let _ = item.ShortcutKeyDescription(&mut hint);
            let name = take_text(name).unwrap_or_default();
            let label = plain_label(&take_text(label).unwrap_or_default());
            let hint = take_text(hint).filter(|hint| !hint.trim().is_empty());
            item.IsEnabled(&mut enabled).ok()?;
            item.IsChecked(&mut checked).ok()?;
            item.CommandId(&mut command).ok()?;
            if label.is_empty() && kind != PageMenuRowKind::Separator {
                return None;
            }
            // Zephium's own rows carry no name of the runtime's, only a label.
            let own = entries.iter().find(|entry| {
                kind == PageMenuRowKind::Command && plain_label(&entry.label) == label
            });
            let glance = label == crate::host::OPEN_IN_GLANCE;
            let icon = (name == "extension" && depth == 0)
                .then(|| item.Icon().ok().as_ref().and_then(read_icon))
                .flatten();
            rows.push(PageMenuRow {
                depth,
                kind,
                name: match own {
                    Some(entry) => entry.command.clone(),
                    None if glance => "glance".to_owned(),
                    None => name,
                },
                label,
                hint: hint.or_else(|| own.and_then(|entry| entry.accelerator.clone())),
                enabled: enabled.as_bool(),
                checked: checked.as_bool(),
                icon,
            });
            let choosable = enabled.as_bool()
                && !matches!(kind, PageMenuRowKind::Separator | PageMenuRowKind::Submenu);
            commands.push(choosable.then_some(command));
            if kind == PageMenuRowKind::Submenu {
                read_rows(&item.Children().ok()?, depth + 1, entries, rows, commands)?;
            }
        }
    }
    Some(())
}
