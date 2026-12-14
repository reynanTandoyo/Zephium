//! Fork (T-948, T-957): the pages that stand over the window outside its
//! split tree, a Glance and a web panel, as one plan for the engine and one
//! projection for the chrome. Both are tabs that live outside every space
//! (`Placement::Mini`), so no list shows them and no session keeps them.

use super::*;
use zephium_core::ports::engine::{OverlayLeaf, OverlayPlan};

#[derive(Default)]
pub(super) struct OverlayState {
    pub(super) glance: Option<glance::Glance>,
    pub(super) glance_generation: u32,
    pub(super) panel: Option<web_panels::WebPanel>,
    pub(super) panel_generation: u32,
    /// The frame's open context menus as last reported, so the Glance
    /// toolbar's cut-out can join them when the chrome floats over the pages.
    pub(super) frame_menus: Vec<Rect>,
    /// The toolbar cut-out last handed to the engine.
    pub(super) toolbar_sent: std::cell::Cell<Option<Rect>>,
}

/// What one layout asks of the overlays.
#[derive(Default)]
pub(super) struct OverlayLayouts {
    pub(super) plan: OverlayPlan,
    pub(super) glance: Option<zephium_ipc::GlanceLayout>,
    pub(super) panel: Option<zephium_ipc::WebPanelLayout>,
    /// Where chrome must come over the pages for the Glance toolbar.
    pub(super) toolbar: Option<Rect>,
}

fn ipc_rect(rect: Rect) -> zephium_ipc::WorkPaneRect {
    zephium_ipc::WorkPaneRect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}

impl Shell {
    /// The pages shown outside the split tree, for lifecycle policy: they are
    /// in front, so they are never put to sleep or discarded while they show.
    pub(super) fn overlay_pages(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.overlay
            .glance
            .as_ref()
            .map(|glance| glance.tab)
            .into_iter()
            .chain(self.overlay.panel.as_ref().map(|panel| panel.tab))
    }

    pub(super) fn overlay_page(&self, id: ItemId) -> bool {
        self.overlay_pages().any(|page| page == id)
    }

    /// The plan and projection for the focused window. `shown` is false while
    /// something modal stands over the window: the pages then leave the
    /// stage, and the Glance keeps its place until it ends.
    pub(super) fn overlay_layouts(&self, shown: bool) -> OverlayLayouts {
        let mut layouts = OverlayLayouts::default();
        let Some(win) = self.windows.focused() else {
            return layouts;
        };
        let live = |id: ItemId| self.items.tab(id).is_some_and(TabState::has_view);
        // Listed bottom to top: the panel, then the Glance over it.
        if let Some(panel) = self
            .overlay
            .panel
            .as_ref()
            .filter(|panel| panel.window == win.id)
        {
            let placed = shown && live(panel.tab) && panel.rect.is_some();
            if let (true, Some(rect)) = (placed, panel.rect) {
                layouts.plan.leaves.push(OverlayLeaf {
                    item: panel.tab,
                    rect,
                });
            }
            layouts.panel = Some(zephium_ipc::WebPanelLayout {
                tab: panel.tab.to_string(),
                title: self
                    .items
                    .tab(panel.tab)
                    .map(|tab| tab.title.clone())
                    .unwrap_or_default(),
                presented: placed,
                generation: panel.generation,
            });
        }
        if let Some(glance) = self
            .overlay
            .glance
            .as_ref()
            .filter(|glance| glance.window == win.id)
        {
            if let (true, true, Some(rects)) = (shown, live(glance.tab), self.glance_rects_now()) {
                layouts.plan.leaves.push(OverlayLeaf {
                    item: glance.tab,
                    rect: rects.page,
                });
                layouts.plan.scrim = true;
                layouts.toolbar = Some(rects.toolbar);
                let tab = self.items.tab(glance.tab);
                layouts.glance = Some(zephium_ipc::GlanceLayout {
                    tab: glance.tab.to_string(),
                    title: tab.map(|tab| tab.title.clone()).unwrap_or_default(),
                    host: tab
                        .and_then(|tab| tab.url.as_ref())
                        .and_then(|url| url.host_str())
                        .unwrap_or_default()
                        .to_owned(),
                    toolbar: ipc_rect(rects.toolbar),
                    loading: tab.is_some_and(|tab| tab.loading),
                    generation: glance.generation,
                });
            }
        }
        layouts
    }

    /// Hands the engine the frame's menus together with the Glance toolbar's
    /// cut-out, once per change, so the chrome stands over the pages there.
    pub(super) fn float_overlay_toolbar(&self, window: WindowId, toolbar: Option<Rect>) {
        if self.overlay.toolbar_sent.get() == toolbar {
            return;
        }
        self.overlay.toolbar_sent.set(toolbar);
        let menus: Vec<Rect> = toolbar
            .into_iter()
            .chain(self.overlay.frame_menus.iter().copied())
            .collect();
        let _ = self.engine.float_menus(window, menus);
    }
}
