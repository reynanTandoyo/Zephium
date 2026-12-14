//! Chrome context menus that open over the pages. The frame reports where its
//! open menu (and submenu) stand; the engine brings the chrome over the pages
//! for those rectangles alone, and puts it back when they are gone.

use super::*;

/// How many rectangles (a menu and its submenus) are passed to the engine.
const MENU_RECT_LIMIT: usize = 4;

/// `menu` cut to a window of `size`, or nothing when it is not a rectangle
/// that is on screen.
fn on_screen(menu: Rect, size: Size) -> Option<Rect> {
    if ![menu.x, menu.y, menu.width, menu.height]
        .iter()
        .all(|v| v.is_finite())
        || menu.width <= 0.0
        || menu.height <= 0.0
    {
        return None;
    }
    let left = menu.x.max(0.0);
    let top = menu.y.max(0.0);
    let right = (menu.x + menu.width).min(size.width);
    let bottom = (menu.y + menu.height).min(size.height);
    (right > left && bottom > top).then(|| Rect::new(left, top, right - left, bottom - top))
}

impl Shell {
    /// The frame's open context menus, in window coordinates; empty when none
    /// is open. A hidden window keeps none.
    pub(super) fn float_chrome_menus(&mut self, menus: Vec<Rect>) {
        let Some(win) = self.windows.focused() else {
            return;
        };
        let (id, size, floating) = (win.id, win.size, win.menus_floating);
        let menus: Vec<Rect> = if self.window_visible {
            menus
                .into_iter()
                .filter_map(|menu| on_screen(menu, size))
                .take(MENU_RECT_LIMIT)
                .collect()
        } else {
            Vec::new()
        };
        // Fork (T-948): the Glance toolbar's cut-out floats with the menus.
        self.overlay.frame_menus = menus.clone();
        // The toolbar leads, so the engine's bound on rectangles never drops it.
        let menus: Vec<Rect> = self
            .overlay
            .toolbar_sent
            .get()
            .into_iter()
            .chain(menus)
            .collect();
        if menus.is_empty() && !floating {
            return;
        }
        self.windows.get_mut(id).unwrap().menus_floating = !menus.is_empty();
        let _ = self.engine.float_menus(id, menus);
    }

    /// Takes the chrome back beneath the pages when the window hides or the
    /// frame reloads while a menu is up: the frame that opened it is gone.
    pub(super) fn clear_floating_menus(&mut self) {
        if self.windows.focused().is_some_and(|win| win.menus_floating) {
            self.float_chrome_menus(Vec::new());
        }
    }
}
