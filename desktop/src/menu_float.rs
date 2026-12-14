//! Lets the browser frame say where its open right-click menu stands, so the
//! engine can bring the chrome over the pages for it. Pages are native views
//! stacked above the chrome, so a DOM menu would otherwise be cut off where
//! it reaches over a page.

use serde::Deserialize;
use tauri::{Manager as _, State, WebviewWindow};
use zephium_app::{Command, Handle};
use zephium_core::geometry::Rect;

use crate::{authorize, shutdown_started, CallerPolicy};

/// A menu and the submenus it has open: all the frame can show at once.
const MAX_MENU_RECTS: usize = 4;

/// One open menu surface in the frame's window coordinates.
#[derive(Clone, Copy, Debug, Deserialize, specta::Type)]
pub(crate) struct MenuFloatRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl From<MenuFloatRect> for Rect {
    fn from(rect: MenuFloatRect) -> Self {
        Rect::new(rect.x, rect.y, rect.width, rect.height)
    }
}

/// The rectangles of the frame's open context menu and submenu, or none once
/// it closed. Main chrome only; the shell sanitizes them again.
#[tauri::command]
#[specta::specta]
pub(crate) fn chrome_menu_float(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    rects: Vec<MenuFloatRect>,
) {
    if !authorize(&caller, CallerPolicy::Main, "chrome_menu_float")
        || shutdown_started(caller.app_handle())
        || rects.len() > MAX_MENU_RECTS
    {
        return;
    }
    shell.dispatch(Command::FloatChromeMenus(
        rects.into_iter().map(Rect::from).collect(),
    ));
}

#[cfg(test)]
mod tests {
    #[test]
    fn chrome_menu_float_is_main_only_and_bounded() {
        let source = include_str!("menu_float.rs");
        let command = source
            .split("fn chrome_menu_float(")
            .nth(1)
            .expect("menu float command")
            .split("#[cfg(test)]")
            .next()
            .expect("bounded menu float command");

        assert!(command.contains(r#"CallerPolicy::Main, "chrome_menu_float""#));
        assert!(command.contains("shutdown_started("));
        assert!(command.contains("rects.len() > MAX_MENU_RECTS"));
        assert!(source.contains("const MAX_MENU_RECTS: usize = 4;"));
        assert!(command.contains("Command::FloatChromeMenus("));
    }
}
