//! Fork (T-958): mouse gestures on Windows. The desktop's raw-input sink
//! reports button transitions and, about once a frame, that the pointer
//! moved. Holding the right button over a page view and dragging draws a
//! stroke, which `zephium_core::gestures` turns into a command the desktop
//! runs. The sink only observes input after it was delivered, so the page
//! still sees the right click: the context menu it would open is refused
//! (`take_menu_suppression`) when, and only when, the stroke was a gesture.
//!
//! Nothing here logs a position or a page: one diagnostics line names the
//! recognised gesture, or the directions of a drag that was none.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, IsChild, WindowFromPoint, RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_5_DOWN,
    RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_DOWN,
    RI_MOUSE_RIGHT_BUTTON_UP,
};
use zephium_core::gestures::{mouse_gestures_enabled, Gesture, StrokeRecogniser};

/// How long after a recognised stroke the page's context menu is refused.
const SUPPRESS_FOR: Duration = Duration::from_millis(600);

type Handler = Rc<dyn Fn(Gesture)>;

thread_local! {
    /// The page views of the browser window, which hold the pointer's target.
    static VIEWS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    static STROKE: RefCell<Option<StrokeRecogniser>> = const { RefCell::new(None) };
    static SUPPRESS_UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

/// The command runner for recognised gestures: the desktop's. Replaces an
/// earlier one.
pub fn set_gesture_handler(handler: impl Fn(Gesture) + 'static) {
    HANDLER.with(|slot| *slot.borrow_mut() = Some(Rc::new(handler)));
}

/// A page view came to exist; only a stroke that starts over one counts.
pub(crate) fn note_view(view: HWND) {
    VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        if !views.contains(&view) {
            views.push(view);
        }
    });
}

pub(crate) fn forget_view(view: HWND) {
    VIEWS.with(|views| views.borrow_mut().retain(|known| *known != view));
}

fn over_a_page(position: POINT) -> bool {
    // SAFETY: a native window query on this UI thread.
    let target = unsafe { WindowFromPoint(position) };
    if target.0.is_null() {
        return false;
    }
    VIEWS.with(|views| {
        views.borrow().iter().any(|view| {
            // SAFETY: IsChild only compares window handle relationships.
            target == *view || unsafe { IsChild(*view, target) }.as_bool()
        })
    })
}

/// Receives mouse button flags from the desktop's raw-input sink, after the
/// input was delivered. Starts a stroke on a right press over a page, ends it
/// on the release, and drops it when another button is pressed.
pub fn record_gesture_button(buttons: u16, position: POINT, _shift: bool, _age: Duration) {
    if !mouse_gestures_enabled() {
        STROKE.with(|stroke| stroke.borrow_mut().take());
        return;
    }
    let buttons = u32::from(buttons);
    if buttons
        & (RI_MOUSE_LEFT_BUTTON_DOWN
            | RI_MOUSE_MIDDLE_BUTTON_DOWN
            | RI_MOUSE_BUTTON_4_DOWN
            | RI_MOUSE_BUTTON_5_DOWN)
        != 0
    {
        STROKE.with(|stroke| stroke.borrow_mut().take());
        return;
    }
    if buttons & RI_MOUSE_RIGHT_BUTTON_DOWN != 0 {
        let starts = over_a_page(position);
        STROKE.with(|stroke| {
            *stroke.borrow_mut() = starts.then(|| StrokeRecogniser::new(position.x, position.y));
        });
    }
    if buttons & RI_MOUSE_RIGHT_BUTTON_UP != 0 {
        let finished = STROKE.with(|stroke| stroke.borrow_mut().take());
        let Some(mut stroke) = finished else {
            return;
        };
        stroke.push(position.x, position.y);
        let Some(gesture) = stroke.finish() else {
            // T-970: a drag that drew something but no gesture says which
            // legs it saw, so a missed close-tab stroke can be read back. A
            // plain right click has no legs and logs nothing.
            if stroke.has_legs() {
                let shape: Vec<&str> = stroke.shape().iter().map(|leg| leg.name()).collect();
                super::pdf_documents::note(format_args!(
                    "gestures: none shape={}",
                    if shape.is_empty() {
                        "wobble".to_owned()
                    } else {
                        shape.join(",")
                    }
                ));
            }
            return;
        };
        SUPPRESS_UNTIL.set(Some(Instant::now() + SUPPRESS_FOR));
        super::pdf_documents::note(format_args!("gestures: recognised {}", gesture.name()));
        let handler = HANDLER.with(|slot| slot.borrow().clone());
        match handler {
            Some(handler) => handler(gesture),
            None => {
                super::pdf_documents::note(format_args!("gestures: no command runner is installed"))
            }
        }
    }
}

/// Follows the pointer for a stroke in progress; called as the pointer moves,
/// at most once a frame.
pub fn gesture_pointer_moved(_window: HWND) {
    if !STROKE.with(|stroke| stroke.borrow().is_some()) {
        return;
    }
    if !mouse_gestures_enabled() {
        STROKE.with(|stroke| stroke.borrow_mut().take());
        return;
    }
    let mut point = POINT::default();
    // SAFETY: reads the cursor position into a local.
    if unsafe { GetCursorPos(&mut point) }.is_err() {
        return;
    }
    STROKE.with(|stroke| {
        if let Some(stroke) = stroke.borrow_mut().as_mut() {
            stroke.push(point.x, point.y);
        }
    });
}

/// True once, right after a recognised stroke: the page's context menu for
/// that release is refused so the gesture does not also open it.
pub(crate) fn take_menu_suppression() -> bool {
    match SUPPRESS_UNTIL.take() {
        Some(until) => Instant::now() < until,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_refusal_is_taken_once_and_lapses() {
        SUPPRESS_UNTIL.set(Some(Instant::now() + Duration::from_secs(5)));
        assert!(take_menu_suppression());
        assert!(!take_menu_suppression());
        SUPPRESS_UNTIL.set(Some(Instant::now()));
        assert!(!take_menu_suppression(), "a lapsed refusal is not applied");
    }

    #[test]
    fn with_gestures_off_a_right_press_starts_no_stroke() {
        zephium_core::gestures::set_mouse_gestures_enabled(false);
        record_gesture_button(
            RI_MOUSE_RIGHT_BUTTON_DOWN as u16,
            POINT { x: 10, y: 10 },
            false,
            Duration::ZERO,
        );
        assert!(STROKE.with(|stroke| stroke.borrow().is_none()));
        // A release with no stroke recognises nothing and refuses no menu.
        record_gesture_button(
            RI_MOUSE_RIGHT_BUTTON_UP as u16,
            POINT { x: 200, y: 10 },
            false,
            Duration::ZERO,
        );
        assert!(!take_menu_suppression());
    }

    #[test]
    fn views_are_remembered_once_and_forgotten() {
        let view = HWND(0x1234 as *mut _);
        note_view(view);
        note_view(view);
        assert_eq!(VIEWS.with(|views| views.borrow().len()), 1);
        forget_view(view);
        assert!(VIEWS.with(|views| views.borrow().is_empty()));
    }
}
