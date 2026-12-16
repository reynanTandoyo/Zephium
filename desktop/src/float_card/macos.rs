//! The float card's window on macOS (T-1114), configured without changing the
//! Objective-C class Tao allocated for it. Same approach as `panel.rs`: borrow
//! the live `NSWindow` on the main thread, call AppKit, never reclass.
//!
//! Three things differ from a free-standing window:
//!
//! - It is a child of the main window while it is on screen. A child window is
//!   ordered above its parent, moves with it and follows it across Spaces and
//!   into full screen, so the card cannot fall behind the page or be left
//!   behind when the window is dragged. Attaching orders the child on screen,
//!   so it happens when the card is shown and never when the window is built;
//!   hiding detaches it and orders it out.
//! - Its corners are clipped on the content layer and AppKit draws the shadow
//!   from the clipped shape, so the card looks like the rest of the interface
//!   and not like a rectangular window with a card inside it. The web view
//!   above it must be transparent for the corners to show.
//! - Placement is in points. A point is a logical pixel, which is what Tauri
//!   calls its logical unit, and AppKit's desktop is one continuous space of
//!   points whatever the scale of each display. The caller therefore feeds
//!   `geometry::place` with scales of 1.0 and desktop coordinates in points,
//!   and hands the result to [`place`], which only flips the vertical axis:
//!   the placement maths count down from the top of the primary display and
//!   AppKit counts up from its bottom.
//!
//! Every function does nothing off the main thread, the only thread AppKit
//! windows may be touched from.

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSColor, NSScreen, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior,
    NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::WebviewWindow;

use super::geometry::Placed;

/// The radius of the card's corners, in points. The card's own CSS uses the
/// same radius for its border so the two edges meet.
pub(crate) const CARD_RADIUS: f64 = 14.0;

/// Borrows the live `NSWindow` of `window` for one main-thread call.
fn with_window<T>(window: &WebviewWindow, f: impl FnOnce(&NSWindow) -> T) -> Option<T> {
    MainThreadMarker::new()?;
    let pointer = window.ns_window().ok()?;
    if pointer.is_null() {
        return None;
    }
    // SAFETY: `ns_window` returns Tao's live `NSWindow` subclass. It is only
    // borrowed for this main-thread call and its class is never changed.
    Some(f(unsafe { &*(pointer as *const NSWindow) }))
}

/// Prepares the float window once, when it is built: a clear background with
/// rounded corners clipped on the content layer, AppKit's shadow, no opening
/// or closing animation and nothing that hides it when the app deactivates.
/// It does not attach or show the window.
pub(crate) fn configure(window: &WebviewWindow) {
    with_window(window, |window| {
        // The card is drawn by the page; AppKit paints nothing of its own.
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        // The card appears and goes at once. AppKit's ordering animation would
        // scale or fade it on top of the page's own motion.
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setHidesOnDeactivate(false);
        // Follows the main window into full screen and stays out of the
        // window cycle and Mission Control.
        window.setCollectionBehavior(
            window.collectionBehavior()
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        if let Some(content) = window.contentView() {
            content.setWantsLayer(true);
            if let Some(layer) = content.layer() {
                layer.setCornerRadius(CARD_RADIUS);
                layer.setMasksToBounds(true);
            }
        }
        // With a clear background the shadow follows the clipped card.
        window.setHasShadow(true);
        window.invalidateShadow();
    });
}

/// Makes `float` a child of `parent` and orders it above, which puts it on
/// screen. Call it when the card is shown, never when the window is built.
/// Returns whether the window is now attached to `parent`.
pub(crate) fn attach(float: &WebviewWindow, parent: &WebviewWindow) -> bool {
    with_window(parent, |parent| {
        with_window(float, |float| {
            let attached = float
                .parentWindow()
                .is_some_and(|current| std::ptr::eq(&*current, parent));
            if !attached {
                // A window has one parent; leave a stale one first.
                if let Some(old) = float.parentWindow() {
                    old.removeChildWindow(float);
                }
                // SAFETY: both windows are live and on the main thread, and
                // `Above` is a documented ordering mode.
                unsafe { parent.addChildWindow_ordered(float, NSWindowOrderingMode::Above) };
            }
            float.parentWindow().is_some()
        })
    })
    .flatten()
    .unwrap_or(false)
}

/// Takes `float` off its parent and orders it out. Safe to call when it is
/// already hidden or has no parent.
pub(crate) fn detach(float: &WebviewWindow) {
    with_window(float, |float| {
        if let Some(parent) = float.parentWindow() {
            parent.removeChildWindow(float);
        }
        float.orderOut(None);
    });
}

/// Whether `float` is attached to a parent, that is, on screen as a card.
pub(crate) fn is_attached(float: &WebviewWindow) -> bool {
    with_window(float, |float| float.parentWindow().is_some()).unwrap_or(false)
}

/// Sets the window's frame in one change from `placed`, whose numbers are
/// points counted from the top-left corner of the primary display (the
/// placement maths run with scales of 1.0 for this). Returns whether the
/// frame was set.
pub(crate) fn place(window: &WebviewWindow, placed: Placed) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    // AppKit lists the primary display, the one with the menu bar and the
    // origin of every screen coordinate, first.
    let Some(primary_height) = NSScreen::screens(mtm)
        .iter()
        .next()
        .map(|screen| screen.frame().size.height)
    else {
        return false;
    };
    let (x, y, width, height) = appkit_frame(placed, primary_height);
    with_window(window, |window| {
        window.setFrame_display(
            NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)),
            true,
        );
        // The shadow was cut for the old frame.
        window.invalidateShadow();
    })
    .is_some()
}

/// Flips a top-left placement into AppKit's bottom-left frame: x and the size
/// stay, y becomes the distance from the primary display's bottom edge to the
/// card's bottom edge. Returns `(x, y, width, height)`.
fn appkit_frame(placed: Placed, primary_height: f64) -> (f64, f64, f64, f64) {
    let height = f64::from(placed.height);
    (
        f64::from(placed.x),
        primary_height - f64::from(placed.y) - height,
        f64::from(placed.width),
        height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(x: i32, y: i32, width: u32, height: u32) -> Placed {
        Placed {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn the_vertical_axis_is_flipped_against_the_primary_display() {
        // A 300 x 200 card 100 points below the top of a 1080 point display
        // has its bottom edge 780 points above the display's bottom.
        assert_eq!(
            appkit_frame(placed(40, 100, 300, 200), 1080.0),
            (40.0, 780.0, 300.0, 200.0)
        );
    }

    #[test]
    fn a_card_at_the_top_edge_ends_at_the_primary_height() {
        let (_, y, _, height) = appkit_frame(placed(0, 0, 100, 100), 900.0);
        assert_eq!(y + height, 900.0);
    }

    #[test]
    fn a_display_above_the_primary_gives_a_negative_top_and_a_high_frame() {
        // Tauri counts a display above the primary at negative y; AppKit puts
        // it above the primary's top edge.
        let (_, y, _, height) = appkit_frame(placed(0, -500, 200, 100), 1080.0);
        assert_eq!(y, 1480.0);
        assert_eq!(y + height, 1580.0);
    }

    #[test]
    fn a_display_left_of_the_primary_keeps_its_negative_x() {
        let (x, ..) = appkit_frame(placed(-1150, 350, 300, 300), 1080.0);
        assert_eq!(x, -1150.0);
    }

    #[test]
    fn flipping_twice_returns_the_placement() {
        let original = placed(12, 345, 280, 360);
        let (_, y, _, height) = appkit_frame(original, 1117.0);
        assert_eq!(1117.0 - y - height, f64::from(original.y));
    }
}
