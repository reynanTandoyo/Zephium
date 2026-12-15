//! Fork (T-948, T-957): the pages that stand over a window outside its split
//! tree, kept per window until the next content layout applies them. The
//! shell sets the plan just before it lays the window out; the layout takes a
//! copy, so a layout already queued is never changed under the native thread.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use zephium_core::ids::WindowId;
use zephium_core::ports::engine::OverlayPlan;

/// Windows that may hold a plan at once; a plan for one more is refused.
const MAX_WINDOWS: usize = 16;

fn plans() -> &'static Mutex<HashMap<WindowId, OverlayPlan>> {
    static PLANS: OnceLock<Mutex<HashMap<WindowId, OverlayPlan>>> = OnceLock::new();
    PLANS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Keeps `plan` for `window`. An empty plan removes the entry. `false` when
/// the plan is not one an engine accepts.
pub(crate) fn set(window: WindowId, plan: OverlayPlan) -> bool {
    if !plan.admitted() {
        return false;
    }
    let mut plans = plans().lock().unwrap_or_else(|e| e.into_inner());
    if plan.leaves.is_empty() && !plan.scrim {
        plans.remove(&window);
        return true;
    }
    if !plans.contains_key(&window) && plans.len() >= MAX_WINDOWS {
        return false;
    }
    plans.insert(window, plan);
    true
}

pub(crate) fn get(window: WindowId) -> OverlayPlan {
    plans()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&window)
        .cloned()
        .unwrap_or_default()
}

/// Whether `item` is the Glance page of some window: the shell lists the
/// Glance last, over a web panel, and dims the pages only while one shows.
#[cfg(target_os = "windows")]
pub(crate) fn is_glance_page(item: zephium_core::ids::ItemId) -> bool {
    plans()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .any(|plan| plan.scrim && plan.leaves.last().is_some_and(|leaf| leaf.item == item))
}

pub(crate) fn forget(window: WindowId) {
    plans()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&window);
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_core::geometry::Rect;
    use zephium_core::ports::engine::OverlayLeaf;

    fn leaf(item: u128) -> OverlayLeaf {
        OverlayLeaf {
            item: zephium_core::ids::ItemId::from(item),
            rect: Rect::new(10.0, 10.0, 300.0, 200.0),
        }
    }

    #[test]
    fn a_plan_is_kept_per_window_and_an_empty_one_clears_it() {
        let window = 9_001;
        assert!(set(
            window,
            OverlayPlan {
                leaves: vec![leaf(1)],
                scrim: true
            }
        ));
        assert_eq!(get(window).leaves.len(), 1);
        assert!(get(window).scrim);
        assert!(set(window, OverlayPlan::default()));
        assert_eq!(get(window), OverlayPlan::default());
        forget(window);
    }

    #[test]
    fn a_malformed_plan_is_refused_whole() {
        let window = 9_002;
        let mut broken = leaf(1);
        broken.rect.width = f64::NAN;
        assert!(!set(
            window,
            OverlayPlan {
                leaves: vec![broken],
                scrim: false
            }
        ));
        assert!(!set(
            window,
            OverlayPlan {
                leaves: vec![leaf(1), leaf(1)],
                scrim: false
            }
        ));
        assert!(!set(
            window,
            OverlayPlan {
                leaves: vec![leaf(1), leaf(2), leaf(3)],
                scrim: false
            }
        ));
        assert_eq!(get(window), OverlayPlan::default());
    }
}
