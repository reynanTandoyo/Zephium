//! Fork (T-948): the pages that stand over the window outside its
//! split tree, the Glance, as one plan for the engine and one projection for
//! the chrome. It is a tab that lives outside every space
//! (`Placement::Mini`), so no list shows it and no session keeps it.

use super::*;
use zephium_core::ports::engine::{OverlayLeaf, OverlayPlan};

#[derive(Default)]
pub(super) struct OverlayState {
    pub(super) glance: Option<glance::Glance>,
    pub(super) glance_generation: u32,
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
                let url = tab.and_then(|tab| tab.url.as_ref());
                layouts.glance = Some(zephium_ipc::GlanceLayout {
                    tab: glance.tab.to_string(),
                    title: tab.map(|tab| tab.title.clone()).unwrap_or_default(),
                    // An extension's page is named by the extension, never by its id.
                    host: url
                        .and_then(|url| {
                            self.extension_page_name(glance.tab, url)
                                .or_else(|| url.host_str().map(str::to_owned))
                        })
                        .unwrap_or_default(),
                    toolbar: ipc_rect(rects.toolbar),
                    loading: tab.is_some_and(|tab| tab.loading),
                    generation: glance.generation,
                    popout: glance.popout,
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
