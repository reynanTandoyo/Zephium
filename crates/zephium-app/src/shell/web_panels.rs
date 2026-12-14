//! Fork (T-957): a pinned web panel, any site as a native page in the tool
//! column beside the rail. The panel's page is a tab that no list shows and
//! no session keeps (it lives outside every space, as a mini window's page
//! does), laid out by the engine as an overlay leaf at the rect the frame
//! measured for the column's slot: a second rect per window, kept out of the
//! split tree, protected from discard while it shows. Which sites are pinned
//! is the frame's to remember (per profile, in `ui.remembered`); Rust holds
//! only the one panel that is open and ends its page when it is hidden.

use super::*;

/// The smallest panel a window may give a page: narrower or shorter than
/// this is not a usable site.
pub const MIN_PANEL_WIDTH: f64 = 200.0;
pub const MIN_PANEL_HEIGHT: f64 = 200.0;

#[derive(Debug)]
pub(super) struct WebPanel {
    pub(super) window: WindowId,
    pub(super) tab: ItemId,
    pub(super) profile: ProfileId,
    /// Where the frame measured the column's slot; none until it reports.
    pub(super) rect: Option<Rect>,
    pub(super) generation: u32,
}

/// Fits a measured slot into a window. `None` when it is not finite or the
/// window cannot hold the smallest panel.
pub(crate) fn clamp_panel_rect(window: Size, rect: Rect) -> Option<Rect> {
    if ![
        rect.x,
        rect.y,
        rect.width,
        rect.height,
        window.width,
        window.height,
    ]
    .iter()
    .all(|value| value.is_finite())
        || window.width < MIN_PANEL_WIDTH
        || window.height < MIN_PANEL_HEIGHT
    {
        return None;
    }
    let width = rect.width.clamp(MIN_PANEL_WIDTH, window.width);
    let height = rect.height.clamp(MIN_PANEL_HEIGHT, window.height);
    Some(Rect::new(
        rect.x.clamp(0.0, window.width - width),
        rect.y.clamp(0.0, window.height - height),
        width,
        height,
    ))
}

impl Shell {
    #[cfg(test)]
    pub(super) fn web_panel_tab(&self) -> Option<ItemId> {
        self.overlay.panel.as_ref().map(|panel| panel.tab)
    }

    fn next_panel_generation(&mut self) -> u32 {
        self.overlay.panel_generation = self.overlay.panel_generation.wrapping_add(1).max(1);
        self.overlay.panel_generation
    }

    /// Shows the panel for `url`, replacing the one showing. The page
    /// is laid out once the frame reports the slot's rect.
    pub(super) fn operation_web_panel_show(
        &mut self,
        url: &str,
        rect: Rect,
    ) -> OperationDisposition {
        let Some((window, profile, size)) = self
            .windows
            .focused()
            .map(|win| (win.id, win.profile, win.size))
        else {
            return operation_result(OperationOutcome::Rejected, OperationReason::NoFocusedWindow);
        };
        let Some(rect) = clamp_panel_rect(size, rect) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        };
        let allowed = url::Url::parse(url).ok().is_some_and(|parsed| {
            matches!(parsed.scheme(), "http" | "https") && navigation::is_allowed(&parsed)
        });
        if !allowed {
            crate::diagnostic!("web-panel: outcome=refused reason=invalid_url");
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        if !self.engine.hosts_overlays()
            || self.incognito_profile(profile)
            || self.profile_deletion_quarantines(profile)
        {
            crate::diagnostic!("web-panel: outcome=refused reason=unavailable");
            return operation_result(
                OperationOutcome::Rejected,
                OperationReason::UnsupportedCommand,
            );
        }
        if self.overlay.panel.is_some() {
            self.close_web_panel("replaced");
        }
        let tab = ItemId::generate();
        if !self.items.insert_tab(tab, Placement::Mini { profile }) {
            crate::diagnostic!("web-panel: outcome=refused reason=item_limit");
            return operation_result(
                OperationOutcome::Rejected,
                OperationReason::ItemLimitReached,
            );
        }
        let generation = self.next_panel_generation();
        self.overlay.panel = Some(WebPanel {
            window,
            tab,
            profile,
            rect: Some(rect),
            generation,
        });
        let effects = self.items.navigate(tab, url);
        let native = self.commit(effects);
        crate::diagnostic!(
            "web-panel: outcome=opened tab={tab} generation={generation} rejected={}",
            native.rejected
        );
        if native.rejected && self.items.tab(tab).is_some_and(|state| !state.has_view()) {
            self.close_web_panel("view_refused");
        }
        mutation_result(native)
    }

    /// The frame measured the slot again; a rect for an earlier showing is
    /// ignored.
    pub(super) fn web_panel_set_rect(&mut self, rect: Rect, generation: u32) {
        let Some(size) = self.windows.focused().map(|win| win.size) else {
            return;
        };
        let Some(panel) = self
            .overlay
            .panel
            .as_mut()
            .filter(|panel| panel.generation == generation)
        else {
            return;
        };
        let Some(rect) = clamp_panel_rect(size, rect) else {
            return;
        };
        if panel.rect == Some(rect) {
            return;
        }
        panel.rect = Some(rect);
        let _ = self.relayout();
    }

    pub(super) fn operation_web_panel_hide(&mut self) -> OperationDisposition {
        if self.overlay.panel.is_none() {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        }
        self.close_web_panel("hidden")
    }

    /// Ends the panel's page and gives the column back.
    pub(super) fn close_web_panel(&mut self, reason: &str) -> OperationDisposition {
        let Some(panel) = self.overlay.panel.take() else {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        };
        self.next_panel_generation();
        let mut native = NativeWork::default();
        if self.items.tab(panel.tab).is_some() {
            self.forget_mini_page(panel.tab);
            let effects = self.items.remove(panel.tab);
            native = self.commit(effects);
        } else {
            native.record(self.relayout());
        }
        crate::diagnostic!(
            "web-panel: outcome=closed reason={reason} tab={}",
            panel.tab
        );
        mutation_result(native)
    }

    /// Ends a panel whose window or profile is no longer in front, or whose
    /// page went away. A panel belongs to the profile that pinned it.
    pub(super) fn prune_web_panel(&mut self) -> bool {
        let Some(panel) = self.overlay.panel.as_ref() else {
            return false;
        };
        let valid = self.items.tab(panel.tab).is_some()
            && self
                .windows
                .focused()
                .is_some_and(|win| win.id == panel.window && win.profile == panel.profile);
        if valid {
            return false;
        }
        self.close_web_panel("pruned");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measured_slot_is_fitted_into_the_window() {
        let window = Size::new(1200.0, 800.0);
        let slot = Rect::new(60.0, 100.0, 336.0, 600.0);
        assert_eq!(clamp_panel_rect(window, slot), Some(slot));
        // Beyond the window on either side: pulled back inside.
        assert_eq!(
            clamp_panel_rect(window, Rect::new(1100.0, 700.0, 336.0, 600.0)),
            Some(Rect::new(864.0, 200.0, 336.0, 600.0))
        );
        assert_eq!(
            clamp_panel_rect(window, Rect::new(-50.0, -50.0, 5000.0, 5000.0)),
            Some(Rect::new(0.0, 0.0, 1200.0, 800.0))
        );
        // Smaller than a usable site: grown to the smallest panel.
        assert_eq!(
            clamp_panel_rect(window, Rect::new(10.0, 10.0, 20.0, 20.0)),
            Some(Rect::new(10.0, 10.0, MIN_PANEL_WIDTH, MIN_PANEL_HEIGHT))
        );
    }

    #[test]
    fn a_slot_that_is_not_a_rectangle_in_a_real_window_is_refused() {
        let window = Size::new(1200.0, 800.0);
        for slot in [
            Rect::new(f64::NAN, 0.0, 300.0, 300.0),
            Rect::new(0.0, f64::INFINITY, 300.0, 300.0),
            // `Rect::new` turns a NaN size into 0; a wire rect can still carry it.
            Rect {
                x: 0.0,
                y: 0.0,
                width: f64::NAN,
                height: 300.0,
            },
        ] {
            assert!(clamp_panel_rect(window, slot).is_none(), "{slot:?}");
        }
        assert!(
            clamp_panel_rect(Size::new(100.0, 800.0), Rect::new(0.0, 0.0, 300.0, 300.0)).is_none()
        );
        assert!(clamp_panel_rect(
            Size::new(f64::NAN, 800.0),
            Rect::new(0.0, 0.0, 300.0, 300.0)
        )
        .is_none());
    }
}
