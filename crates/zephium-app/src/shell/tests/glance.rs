//! Fork (T-948): the Glance state machine in the shell.

use super::work_pane::{setup_with_layout_sink, LayoutSink};
use super::*;
use crate::api::GlanceAction;
use zephium_core::ports::engine::OverlayPlan;

fn glance_layout(layouts: &LayoutSink) -> Option<zephium_ipc::GlanceLayout> {
    layouts
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|layout| layout.glance.clone())
}

fn last_plan(engine: &FakeEngine) -> OverlayPlan {
    engine
        .overlay_plans
        .lock()
        .unwrap()
        .last()
        .map(|(_, plan)| plan.clone())
        .unwrap_or_default()
}

/// A shell with one page in front, ready for a link to be previewed over it.
fn with_page() -> (Shell, Arc<FakeEngine>, Screen, LayoutSink, ItemId) {
    let (mut shell, engine, screen, layouts) = setup_with_layout_sink();
    shell.handle(Command::Bootstrap);
    let first = active_id(&screen);
    navigate_and_commit(&mut shell, first, "example.com");
    (shell, engine, screen, layouts, first)
}

#[test]
fn a_link_opens_in_a_glance_outside_every_list() {
    let (mut shell, engine, screen, layouts, first) = with_page();
    let tabs_before = last(&screen).tabs.len();
    shell.on_glance_requested(first, "https://example.org/article");

    let glance = shell.overlay.glance.as_ref().expect("glance is open");
    let tab = glance.tab;
    assert_eq!(glance.opener, first);
    assert!(
        matches!(
            shell.items.get(tab).unwrap().placement,
            Placement::Mini { .. }
        ),
        "the page lives outside every space until it is kept"
    );
    assert_eq!(last(&screen).tabs.len(), tabs_before, "no list shows it");
    assert_eq!(shell.windows.focused().unwrap().active, Some(first));

    let plan = last_plan(&engine);
    assert_eq!(plan.leaves.len(), 1);
    assert_eq!(plan.leaves[0].item, tab);
    assert!(plan.scrim, "the pages beneath are dimmed");
    let rects = shell.glance_rects_now().unwrap();
    assert_eq!(plan.leaves[0].rect, rects.page);

    let layout = glance_layout(&layouts).expect("toolbar projected");
    assert_eq!(layout.tab, tab.to_string());
    assert_eq!(layout.generation, glance.generation);
    assert_eq!(layout.toolbar.x, rects.toolbar.x);
    assert_eq!(layout.toolbar.height, rects.toolbar.height);
    // The chrome comes over the pages for the toolbar's cut-out.
    let floats = engine.menu_floats.lock().unwrap();
    assert_eq!(floats.last().unwrap().1, vec![rects.toolbar]);
    drop(floats);
    assert!(shell.discard_protected_leaves().contains(&tab));
    assert!(shell.items.tab(tab).is_some_and(TabState::has_view));
}

#[test]
fn only_a_link_of_the_page_in_front_is_previewed() {
    let (mut shell, _engine, screen, _layouts, first) = with_page();
    shell.handle(Command::Open);
    let second = active_id(&screen);
    assert_ne!(first, second);
    // A link of a background tab is not in front: nothing opens.
    shell.on_glance_requested(first, "https://example.org/");
    assert!(shell.overlay.glance.is_none());
    shell.on_glance_requested(ItemId::generate(), "https://example.org/");
    assert!(shell.overlay.glance.is_none());
}

#[test]
fn an_address_that_is_not_a_web_page_is_never_previewed() {
    let (mut shell, _engine, screen, _layouts, first) = with_page();
    let before = last(&screen).tabs.len();
    for refused in [
        "javascript:alert(1)",
        "file:///c:/secret.txt",
        "chrome-extension://abc/page.html",
        "https://user:secret@example.org/",
        "not a url",
        "",
    ] {
        shell.on_glance_requested(first, refused);
        assert!(shell.overlay.glance.is_none(), "{refused}");
    }
    assert_eq!(last(&screen).tabs.len(), before, "and none opens as a tab");
}

#[test]
fn an_engine_that_cannot_float_a_page_opens_the_link_as_a_tab() {
    let (mut shell, engine, screen, _layouts, first) = with_page();
    engine
        .overlays_unsupported
        .store(true, std::sync::atomic::Ordering::Release);
    let before = last(&screen).tabs.len();
    shell.on_glance_requested(first, "https://example.org/article");
    assert!(shell.overlay.glance.is_none());
    assert_eq!(last(&screen).tabs.len(), before + 1);
}

#[test]
fn a_window_too_small_for_a_glance_opens_the_link_as_a_tab() {
    let (mut shell, _engine, screen, _layouts, first) = with_page();
    shell.handle(Command::SetWindowSize(Size::new(700.0, 480.0)));
    let before = last(&screen).tabs.len();
    shell.on_glance_requested(first, "https://example.org/article");
    assert!(shell.overlay.glance.is_none());
    assert_eq!(last(&screen).tabs.len(), before + 1);
}

#[test]
fn closing_ends_the_page_and_gives_the_stage_back() {
    let (mut shell, engine, _screen, layouts, first) = with_page();
    shell.on_glance_requested(first, "https://example.org/article");
    let (tab, generation) = {
        let glance = shell.overlay.glance.as_ref().unwrap();
        (glance.tab, glance.generation)
    };
    shell.handle(Command::GlanceAction {
        action: GlanceAction::Close,
        generation,
    });
    assert!(shell.overlay.glance.is_none());
    assert!(shell.items.tab(tab).is_none(), "closing destroys the item");
    assert_eq!(glance_layout(&layouts), None);
    assert_eq!(last_plan(&engine), OverlayPlan::default());
    assert!(engine
        .calls
        .lock()
        .unwrap()
        .iter()
        .any(|call| call == &format!("close {tab}")));
    assert_eq!(
        engine.menu_floats.lock().unwrap().last().unwrap().1,
        Vec::<Rect>::new(),
        "the chrome goes back beneath the pages"
    );
    assert_eq!(shell.windows.focused().unwrap().active, Some(first));
}

#[test]
fn escape_in_the_glance_page_closes_it_and_escape_elsewhere_does_not() {
    let (mut shell, engine, _screen, _layouts, first) = with_page();
    shell.on_glance_requested(first, "https://example.org/article");
    let tab = shell.overlay.glance.as_ref().unwrap().tab;

    shell.handle(Command::GlanceEscape { tab: first });
    assert!(
        shell.overlay.glance.is_some(),
        "Escape in the page beneath leaves the Glance open"
    );

    shell.handle(Command::GlanceEscape { tab });
    assert!(shell.overlay.glance.is_none());
    assert!(shell.items.tab(tab).is_none(), "closing destroys the item");
    assert_eq!(last_plan(&engine), OverlayPlan::default());
    assert_eq!(shell.windows.focused().unwrap().active, Some(first));
}

#[test]
fn a_button_drawn_for_an_earlier_glance_is_ignored() {
    let (mut shell, _engine, _screen, _layouts, first) = with_page();
    shell.on_glance_requested(first, "https://example.org/one");
    let old = shell.overlay.glance.as_ref().unwrap().generation;
    shell.on_glance_requested(first, "https://example.org/two");
    let (tab, generation) = {
        let glance = shell.overlay.glance.as_ref().unwrap();
        (glance.tab, glance.generation)
    };
    assert_ne!(old, generation, "a new link is a new glance");
    shell.handle(Command::GlanceAction {
        action: GlanceAction::Close,
        generation: old,
    });
    assert_eq!(shell.glance_tab(), Some(tab), "the stale press did nothing");
    let disposition = shell.operation_glance_action(GlanceAction::OpenAsTab, old);
    assert_eq!(disposition.outcome, OperationOutcome::NoOp);
    assert_eq!(shell.glance_tab(), Some(tab));
}

#[test]
fn a_second_link_replaces_the_first_glance_and_ends_its_page() {
    let (mut shell, _engine, _screen, _layouts, first) = with_page();
    shell.on_glance_requested(first, "https://example.org/one");
    let one = shell.glance_tab().unwrap();
    shell.on_glance_requested(first, "https://example.org/two");
    let two = shell.glance_tab().unwrap();
    assert_ne!(one, two);
    assert!(shell.items.tab(one).is_none());
    assert!(shell.items.tab(two).is_some());
}

#[test]
fn keeping_it_as_a_tab_puts_it_after_the_page_it_came_from_in_front() {
    let (mut shell, engine, screen, layouts, first) = with_page();
    shell.on_glance_requested(first, "https://example.org/article");
    let (tab, generation) = {
        let glance = shell.overlay.glance.as_ref().unwrap();
        (glance.tab, glance.generation)
    };
    shell.handle(Command::GlanceAction {
        action: GlanceAction::OpenAsTab,
        generation,
    });
    assert!(shell.overlay.glance.is_none());
    assert_eq!(glance_layout(&layouts), None);
    assert_eq!(last_plan(&engine), OverlayPlan::default());
    let state = last(&screen);
    let listed: Vec<String> = state.tabs.iter().map(|tab| tab.id.clone()).collect();
    let at = listed
        .iter()
        .position(|id| *id == first.to_string())
        .unwrap();
    assert_eq!(listed[at + 1], tab.to_string(), "right after its opener");
    assert_eq!(state.active.as_deref(), Some(tab.to_string().as_str()));
    assert!(
        shell.items.tab(tab).is_some_and(TabState::has_view),
        "the live page is kept, not reloaded"
    );
    assert!(matches!(
        shell.items.get(tab).unwrap().placement,
        Placement::Space { .. }
    ));
}

#[test]
fn keeping_it_in_a_split_shows_both_pages_with_the_opener_in_front() {
    let (mut shell, engine, screen, _layouts, first) = with_page();
    shell.on_glance_requested(first, "https://example.org/article");
    let (tab, generation) = {
        let glance = shell.overlay.glance.as_ref().unwrap();
        (glance.tab, glance.generation)
    };
    shell.handle(Command::GlanceAction {
        action: GlanceAction::OpenInSplit,
        generation,
    });
    assert!(shell.overlay.glance.is_none());
    let win = shell.windows.focused().unwrap();
    let tree = win.splits.as_ref().expect("a split holds both pages");
    assert!(tree.contains(first) && tree.contains(tab));
    assert_eq!(win.active, Some(first));
    assert_eq!(
        last(&screen)
            .split_group
            .as_ref()
            .map(|group| group.members.len()),
        Some(2)
    );
    let mut shown = engine.last_layout();
    shown.sort();
    let mut expected = vec![first.to_string(), tab.to_string()];
    expected.sort();
    assert_eq!(shown, expected);
    assert_eq!(last_plan(&engine), OverlayPlan::default());
}

#[test]
fn another_page_coming_to_the_front_ends_the_glance() {
    let (mut shell, engine, _screen, layouts, first) = with_page();
    shell.on_glance_requested(first, "https://example.org/article");
    let tab = shell.glance_tab().unwrap();
    shell.handle(Command::Open);
    assert!(shell.overlay.glance.is_none());
    assert!(shell.items.tab(tab).is_none());
    assert_eq!(glance_layout(&layouts), None);
    assert_eq!(last_plan(&engine), OverlayPlan::default());
}

#[test]
fn the_close_key_ends_the_glance_before_any_tab() {
    let (mut shell, _engine, _screen, _layouts, first) = with_page();
    shell.on_glance_requested(first, "https://example.org/article");
    let tab = shell.glance_tab().unwrap();
    let disposition = shell.operation_run_command("tab.close");
    assert_ne!(disposition.outcome, OperationOutcome::Rejected);
    assert!(shell.overlay.glance.is_none());
    assert!(shell.items.tab(tab).is_none());
    assert!(shell.items.tab(first).is_some(), "the page under it stays");
}

#[test]
fn a_page_that_opens_a_window_from_a_glance_opens_a_tab_in_front() {
    let (mut shell, _engine, screen, _layouts, first) = with_page();
    shell.on_glance_requested(first, "https://example.org/article");
    let tab = shell.glance_tab().unwrap();
    let before = last(&screen).tabs.len();
    shell.handle(Command::Engine(EngineEvent::NewWindowRequested {
        id: tab,
        url: "https://example.net/next".into(),
    }));
    assert_eq!(last(&screen).tabs.len(), before + 1);
}

#[test]
fn the_engine_event_opens_a_glance_for_the_page_it_names() {
    let (mut shell, _engine, _screen, _layouts, first) = with_page();
    shell.handle(Command::Engine(EngineEvent::GlanceRequested {
        id: first,
        url: "https://example.org/article".into(),
    }));
    assert!(shell.overlay.glance.is_some());
}
