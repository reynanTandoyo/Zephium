//! Fork (T-948): Glance, a link previewed in a floating page over the tab it
//! came from. The page is a tab of its own that no list shows and no session
//! keeps (it lives outside every space, as a mini window's page does), laid
//! out by the engine as an overlay leaf: rounded, above the split pages, with
//! the pages beneath dimmed. The person keeps it as a tab, keeps it beside
//! the page it came from, or closes it, which ends the page. Geometry is
//! session-only and Rust-owned; the chrome draws only the toolbar.

use super::*;
use crate::api::GlanceAction;

/// The toolbar the chrome draws above the Glance page, and the gap under it.
pub const GLANCE_TOOLBAR_HEIGHT: f64 = 40.0;
const GLANCE_TOOLBAR_GAP: f64 = 8.0;
/// The toolbar never stands higher than this in the window: the Windows
/// buttons occupy the top 32 px of every view.
const GLANCE_MIN_TOP: f64 = 40.0;
/// The smallest toolbar-and-page band worth showing.
const GLANCE_MIN_BAND: f64 = 280.0;
/// A content area narrower or shorter than this cannot hold a Glance, which
/// then opens its link as an ordinary tab instead.
const MIN_GLANCE_CONTENT: Size = Size {
    width: 600.0,
    height: 420.0,
};
/// Fork (T-1190): the largest page of an extension's popout, the size such a
/// page asks for (Bitwarden: 480 wide). It never grows with the window.
const POPOUT_PAGE: Size = Size {
    width: 480.0,
    height: 640.0,
};

#[derive(Debug)]
pub(super) struct Glance {
    pub(super) window: WindowId,
    /// The Glance's own page. It is a `Placement::Mini` tab until kept.
    pub(super) tab: ItemId,
    /// The tab the link came from, in front when the Glance opened. The
    /// Glance ends if another page comes to the front.
    pub(super) opener: ItemId,
    pub(super) profile: ProfileId,
    pub(super) space: SpaceId,
    pub(super) generation: u32,
    /// Fork (T-1190): an extension's passkey popout instead of a link.
    pub(super) popout: bool,
}

/// The page in front a Glance opens over.
#[derive(Clone, Copy)]
struct GlanceBase {
    window: WindowId,
    profile: ProfileId,
    space: SpaceId,
    tab: ItemId,
}

/// Where the Glance's page and toolbar stand in a content area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlanceRects {
    pub page: Rect,
    pub toolbar: Rect,
}

/// The page takes 80% of the content's width and 88% of its height with the
/// toolbar above it, the whole centred. `None` when the content is too small.
pub(crate) fn glance_rects(content: Rect) -> Option<GlanceRects> {
    if ![content.x, content.y, content.width, content.height]
        .iter()
        .all(|value| value.is_finite())
        || content.width < MIN_GLANCE_CONTENT.width
        || content.height < MIN_GLANCE_CONTENT.height
    {
        return None;
    }
    let width = (content.width * 0.8).round();
    // The same margin above and below, never less than what keeps the
    // toolbar clear of the window buttons' row (fork-ui-rules, DEC-023).
    let margin = ((content.height * 0.12) / 2.0)
        .max(GLANCE_MIN_TOP - content.y)
        .max(0.0)
        .round();
    let band = content.height - 2.0 * margin;
    if band < GLANCE_MIN_BAND {
        return None;
    }
    let x = (content.x + (content.width - width) / 2.0).round();
    let top = content.y + margin;
    let toolbar = Rect::new(x, top, width, GLANCE_TOOLBAR_HEIGHT);
    let offset = GLANCE_TOOLBAR_HEIGHT + GLANCE_TOOLBAR_GAP;
    let page = Rect::new(x, top + offset, width, band - offset);
    Some(GlanceRects { page, toolbar })
}

/// Fork (T-1190): an extension's popout in the middle of where a Glance would
/// stand, no larger than such a page is made for.
pub(crate) fn popout_rects(content: Rect) -> Option<GlanceRects> {
    let room = glance_rects(content)?;
    let width = room.page.width.min(POPOUT_PAGE.width);
    let height = room.page.height.min(POPOUT_PAGE.height);
    let x = (content.x + (content.width - width) / 2.0).round();
    let down = ((room.page.height - height) / 2.0).round();
    Some(GlanceRects {
        page: Rect::new(x, room.page.y + down, width, height),
        toolbar: Rect::new(x, room.toolbar.y + down, width, room.toolbar.height),
    })
}

impl Shell {
    #[cfg(test)]
    pub(super) fn glance_tab(&self) -> Option<ItemId> {
        self.overlay.glance.as_ref().map(|glance| glance.tab)
    }

    fn next_glance_generation(&mut self) -> u32 {
        self.overlay.glance_generation = self.overlay.glance_generation.wrapping_add(1).max(1);
        self.overlay.glance_generation
    }

    /// The page in front that a link may be previewed over: the focused
    /// window's active tab, with no browser page standing over it.
    fn glance_base(&self) -> Option<GlanceBase> {
        let win = self.windows.focused()?;
        let active = win.active?;
        (self.active_browser_page().is_none()
            && self.window_visible
            && self.item_in_scope(active, win.profile, win.space))
        .then_some(GlanceBase {
            window: win.id,
            profile: win.profile,
            space: win.space,
            tab: active,
        })
    }

    /// Whether `source` is the page in front, or shares its split.
    fn glance_source_in_front(&self, source: ItemId, base: ItemId) -> bool {
        source == base
            || self
                .windows
                .focused()
                .and_then(|win| win.splits.as_ref())
                .is_some_and(|tree| tree.contains(source) && tree.contains(base))
    }

    /// Whether a page of `profile` can float over the window right now.
    fn glance_can_float(&self, profile: ProfileId) -> bool {
        self.engine.hosts_overlays()
            && !self.incognito_profile(profile)
            && !self.profile_deletion_quarantines(profile)
            && self.glance_rects_now().is_some()
    }

    /// The engine reports "Open in Glance" chosen on a link of `source`.
    pub(super) fn on_glance_requested(&mut self, source: ItemId, url: &str) {
        let Some(base) = self.glance_base() else {
            crate::diagnostic!("glance: outcome=refused reason=no_base source={source}");
            return;
        };
        // Only a link of the page in front, or of its split, is previewed.
        if !self.glance_source_in_front(source, base.tab) {
            crate::diagnostic!("glance: outcome=refused reason=not_in_front source={source}");
            return;
        }
        let allowed = url::Url::parse(url).ok().is_some_and(|parsed| {
            matches!(parsed.scheme(), "http" | "https") && navigation::is_allowed(&parsed)
        });
        if !allowed || !self.glance_can_float(base.profile) {
            // Too small, private or unsupported: the link opens as a tab, as
            // the page's own "open in new tab" would.
            crate::diagnostic!("glance: outcome=fallback reason=unavailable source={source}");
            if allowed {
                self.open_linked_tab(source, url);
            }
            return;
        }
        let _ = self.show_glance(base, source, url, false);
    }

    /// Fork (T-1190): floats an extension's popout over the page that asked
    /// for it. `false` when it cannot, and the caller opens it as a tab.
    pub(super) fn open_popout_glance(&mut self, source: ItemId, url: &str) -> bool {
        let base = self.glance_base().filter(|base| {
            self.glance_source_in_front(source, base.tab) && self.glance_can_float(base.profile)
        });
        let Some(base) = base else {
            crate::diagnostic!(
                "glance: outcome=fallback reason=popout_unavailable source={source}"
            );
            return false;
        };
        self.show_glance(base, source, url, true)
    }

    /// Opens `url` as the window's Glance; `false` when no page came up.
    fn show_glance(&mut self, base: GlanceBase, source: ItemId, url: &str, popout: bool) -> bool {
        // One Glance at a time: a new link replaces the one showing.
        if self.overlay.glance.is_some() {
            self.close_glance("replaced");
        }
        let tab = ItemId::generate();
        let placement = Placement::Mini {
            profile: base.profile,
        };
        if !self.items.insert_tab(tab, placement) {
            crate::diagnostic!("glance: outcome=refused reason=item_limit source={source}");
            return false;
        }
        let generation = self.next_glance_generation();
        self.overlay.glance = Some(Glance {
            window: base.window,
            tab,
            opener: base.tab,
            profile: base.profile,
            space: base.space,
            generation,
            popout,
        });
        if popout {
            // Kept as a tab, it still hands back to the page that asked.
            self.note_extension_popout(source, tab, url);
        }
        self.cancel_page_permission_if_not_foreground();
        let effects = self.items.navigate(tab, url);
        let native = self.commit(effects);
        if self.engine.focus_page(tab) != NativeDispatch::Scheduled {
            crate::diagnostic!("glance: focus not scheduled tab={tab}");
        }
        crate::diagnostic!(
            "glance: outcome=opened popout={popout} tab={tab} source={source} generation={generation} rejected={}",
            native.rejected
        );
        if native.rejected && self.items.tab(tab).is_some_and(|state| !state.has_view()) {
            self.close_glance("view_refused");
            return false;
        }
        true
    }

    /// The Glance's page and toolbar in the focused window right now.
    pub(super) fn glance_rects_now(&self) -> Option<GlanceRects> {
        let content = self.content_region();
        if self
            .overlay
            .glance
            .as_ref()
            .is_some_and(|glance| glance.popout)
        {
            popout_rects(content)
        } else {
            glance_rects(content)
        }
    }

    /// The toolbar's choice. A press drawn for an earlier Glance is ignored.
    pub(super) fn operation_glance_action(
        &mut self,
        action: GlanceAction,
        generation: u32,
    ) -> OperationDisposition {
        let Some(tab) = self
            .overlay
            .glance
            .as_ref()
            .filter(|glance| glance.generation == generation)
            .map(|glance| glance.tab)
        else {
            crate::diagnostic!("glance: outcome=stale action={action:?} generation={generation}");
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        };
        match action {
            GlanceAction::Close => self.close_glance("closed"),
            GlanceAction::OpenAsTab => self.adopt_glance(tab, false),
            GlanceAction::OpenInSplit => self.adopt_glance(tab, true),
        }
    }

    /// Escape pressed in a page: the Glance closes when it is that page's.
    pub(super) fn escape_glance(&mut self, tab: ItemId) {
        if self
            .overlay
            .glance
            .as_ref()
            .is_some_and(|glance| glance.tab == tab)
        {
            let _ = self.close_glance("escape");
        } else {
            crate::diagnostic!("glance: escape ignored reason=not_glance");
        }
    }

    /// Ends the Glance and its page, and gives the stage back.
    pub(super) fn close_glance(&mut self, reason: &str) -> OperationDisposition {
        let Some(glance) = self.overlay.glance.take() else {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        };
        self.next_glance_generation();
        let mut native = NativeWork::default();
        if self.items.tab(glance.tab).is_some() {
            self.forget_mini_page(glance.tab);
            self.forget_extension_popout(glance.tab);
            let effects = self.items.remove(glance.tab);
            native = self.commit(effects);
        } else {
            native.record(self.relayout());
        }
        // Fork (T-1190): the website that asked goes on where it stood.
        if glance.popout
            && self
                .glance_base()
                .is_some_and(|base| base.tab == glance.opener)
            && self.engine.focus_page(glance.opener) != NativeDispatch::Scheduled
        {
            crate::diagnostic!("glance: focus not scheduled tab={}", glance.opener);
        }
        crate::diagnostic!("glance: outcome=closed reason={reason} tab={}", glance.tab);
        mutation_result(native)
    }

    /// Keeps the Glance's page as a tab of the space it was opened over,
    /// right after the tab it came from. With `split`, the page also takes a
    /// pane beside that tab; if the split is refused it stays a tab.
    fn adopt_glance(&mut self, tab: ItemId, split: bool) -> OperationDisposition {
        let Some(glance) = self.overlay.glance.as_ref() else {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        };
        let (opener, profile, space) = (glance.opener, glance.profile, glance.space);
        // An extension's popout is kept as a tab only.
        let split = split && !glance.popout;
        let in_front = self.windows.focused().is_some_and(|win| {
            win.profile == profile && win.space == space && win.active == Some(opener)
        });
        let today = Placement::Space {
            space,
            section: SpaceSection::Today,
        };
        let roots = self.items.roots(today);
        let before = roots
            .iter()
            .position(|root| *root == opener)
            .and_then(|at| roots.get(at + 1).copied())
            .filter(|next| *next != tab);
        if !in_front || !self.items.move_tab_to_root(tab, today, before) {
            crate::diagnostic!("glance: outcome=refused reason=adopt_unavailable tab={tab}");
            return self.close_glance("adopt_unavailable");
        }
        // The page is a tab now: the Glance state ends before the layout
        // that shows it in the tree.
        self.overlay.glance = None;
        self.next_glance_generation();
        let mut native = NativeWork::default();
        let outcome = if split {
            let disposition = self.operation_split(tab, Axis::Row);
            let split_applied = self
                .windows
                .focused()
                .and_then(|win| win.splits.as_ref())
                .is_some_and(|tree| tree.contains(tab));
            if !split_applied {
                // The split was refused: keep the page as the front tab.
                let effects = self.focus_tab(tab);
                native.merge(self.commit(effects));
                "tab_after_split_refused"
            } else {
                native.merge(self.commit(Vec::new()));
                let _ = disposition;
                "split"
            }
        } else {
            let effects = self.focus_tab(tab);
            native.merge(self.commit(effects));
            "tab"
        };
        crate::diagnostic!("glance: outcome=adopted as={outcome} tab={tab}");
        mutation_result(native)
    }

    /// Ends a Glance that no longer belongs to the page in front: another tab
    /// or space came forward, a browser page opened, its page went away.
    pub(super) fn prune_glance(&mut self) -> bool {
        let Some(glance) = self.overlay.glance.as_ref() else {
            return false;
        };
        let valid = self.items.tab(glance.tab).is_some()
            && self.active_browser_page().is_none()
            && self.windows.focused().is_some_and(|win| {
                win.id == glance.window
                    && win.profile == glance.profile
                    && win.space == glance.space
                    && win.active == Some(glance.opener)
            });
        if valid {
            return false;
        }
        self.close_glance("pruned");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glance_is_centred_in_the_content_with_its_toolbar_above() {
        let content = Rect::new(250.0, 8.0, 940.0, 784.0);
        let rects = glance_rects(content).expect("room for a glance");
        let centre = |rect: Rect| rect.x + rect.width / 2.0;
        assert_eq!(centre(rects.page), centre(content));
        assert_eq!(centre(rects.toolbar), centre(content));
        assert_eq!(rects.page.width, 752.0);
        assert!(rects.toolbar.y >= GLANCE_MIN_TOP);
        assert_eq!(rects.toolbar.height, GLANCE_TOOLBAR_HEIGHT);
        assert!(rects.toolbar.y + rects.toolbar.height < rects.page.y);
        let (page, bar) = (rects.page, rects.toolbar);
        // The whole glance stays inside the content, vertically centred.
        assert!(bar.y >= content.y);
        assert!(page.y + page.height <= content.y + content.height);
        let above = bar.y - content.y;
        let below = content.y + content.height - (page.y + page.height);
        assert!((above - below).abs() <= 1.0, "{above} {below}");
    }

    #[test]
    fn a_popout_stands_in_the_middle_at_its_own_size() {
        let content = Rect::new(250.0, 8.0, 1600.0, 1000.0);
        let rects = popout_rects(content).expect("room for a popout");
        assert_eq!((rects.page.width, rects.page.height), (480.0, 640.0));
        assert_eq!(rects.toolbar.width, rects.page.width);
        assert_eq!(rects.toolbar.x, rects.page.x);
        assert_eq!(
            rects.page.x + rects.page.width / 2.0,
            content.x + content.width / 2.0
        );
        assert!(rects.toolbar.y + rects.toolbar.height < rects.page.y);
        // A low window gives it the height a Glance has there.
        let low = Rect::new(0.0, 0.0, 700.0, 460.0);
        let (popout, glance) = (popout_rects(low).unwrap(), glance_rects(low).unwrap());
        assert_eq!(popout.page.height, glance.page.height);
        assert_eq!(popout.toolbar.y, glance.toolbar.y);
        assert!(popout_rects(Rect::new(0.0, 0.0, 599.0, 800.0)).is_none());
    }

    #[test]
    fn the_toolbar_never_stands_in_the_window_buttons_row() {
        // A content area that begins at the very top of a short window.
        let content = Rect::new(0.0, 0.0, 700.0, 460.0);
        let rects = glance_rects(content).expect("room for a glance");
        assert!(rects.toolbar.y >= GLANCE_MIN_TOP, "{rects:?}");
        assert!(rects.page.y + rects.page.height <= content.height);
        assert!(rects.page.height > 100.0);
    }

    #[test]
    fn a_content_too_small_for_a_glance_has_none() {
        assert!(glance_rects(Rect::new(0.0, 0.0, 599.0, 800.0)).is_none());
        assert!(glance_rects(Rect::new(0.0, 0.0, 900.0, 419.0)).is_none());
        assert!(glance_rects(Rect::new(0.0, 0.0, f64::NAN, 800.0)).is_none());
        assert!(glance_rects(Rect::new(f64::INFINITY, 0.0, 900.0, 800.0)).is_none());
        assert!(glance_rects(Rect::new(0.0, 0.0, 600.0, 420.0)).is_some());
    }
}
