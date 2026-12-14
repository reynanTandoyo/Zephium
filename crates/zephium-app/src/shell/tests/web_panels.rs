//! Fork (T-957): the web panel in the tool column, in the shell.

use super::work_pane::{setup_with_layout_sink, LayoutSink};
use super::*;
use zephium_core::ports::engine::OverlayPlan;

fn panel_layout(layouts: &LayoutSink) -> Option<zephium_ipc::WebPanelLayout> {
    layouts
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|layout| layout.web_panel.clone())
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

fn slot() -> Rect {
    Rect::new(64.0, 96.0, 336.0, 640.0)
}

fn with_page() -> (Shell, Arc<FakeEngine>, Screen, LayoutSink, ItemId) {
    let (mut shell, engine, screen, layouts) = setup_with_layout_sink();
    shell.handle(Command::Bootstrap);
    let first = active_id(&screen);
    navigate_and_commit(&mut shell, first, "example.com");
    (shell, engine, screen, layouts, first)
}

#[test]
fn a_panel_stands_at_the_slot_the_frame_measured_outside_the_split_tree() {
    let (mut shell, engine, screen, layouts, first) = with_page();
    let tabs_before = last(&screen).tabs.len();
    let shown = shell.operation_web_panel_show("https://example.org/chat", slot());
    assert_ne!(shown.outcome, OperationOutcome::Rejected);

    let tab = shell.web_panel_tab().expect("panel open");
    assert!(matches!(
        shell.items.get(tab).unwrap().placement,
        Placement::Mini { .. }
    ));
    assert_eq!(last(&screen).tabs.len(), tabs_before, "no list shows it");
    assert_eq!(shell.windows.focused().unwrap().active, Some(first));
    assert!(
        engine.last_layout().iter().all(|id| *id != tab.to_string()),
        "it is not a leaf of the split tree"
    );
    let plan = last_plan(&engine);
    assert_eq!(plan.leaves.len(), 1);
    assert_eq!(plan.leaves[0].item, tab);
    assert_eq!(plan.leaves[0].rect, slot());
    assert!(!plan.scrim, "a panel dims nothing");
    let layout = panel_layout(&layouts).expect("panel projected");
    assert_eq!(layout.tab, tab.to_string());
    assert!(layout.presented);
    assert!(shell.discard_protected_leaves().contains(&tab));
}

#[test]
fn the_slot_follows_the_frame_and_a_late_report_is_ignored() {
    let (mut shell, engine, _screen, layouts, _first) = with_page();
    shell.operation_web_panel_show("https://example.org/chat", slot());
    let generation = panel_layout(&layouts).unwrap().generation;
    let moved = Rect::new(80.0, 96.0, 400.0, 600.0);
    shell.handle(Command::WebPanelSetRect {
        rect: moved,
        generation,
    });
    assert_eq!(last_plan(&engine).leaves[0].rect, moved);
    shell.handle(Command::WebPanelSetRect {
        rect: slot(),
        generation: generation.wrapping_add(3),
    });
    assert_eq!(last_plan(&engine).leaves[0].rect, moved, "stale generation");
    // A slot beyond the window is pulled back inside it.
    shell.handle(Command::WebPanelSetRect {
        rect: Rect::new(1190.0, 790.0, 400.0, 600.0),
        generation,
    });
    let placed = last_plan(&engine).leaves[0].rect;
    assert!(placed.x + placed.width <= 1200.0 && placed.y + placed.height <= 800.0);
}

#[test]
fn hiding_ends_the_panel_page_and_a_second_hide_does_nothing() {
    let (mut shell, engine, _screen, layouts, _first) = with_page();
    shell.operation_web_panel_show("https://example.org/chat", slot());
    let tab = shell.web_panel_tab().unwrap();
    let hidden = shell.operation_web_panel_hide();
    assert_ne!(hidden.outcome, OperationOutcome::Rejected);
    assert!(shell.web_panel_tab().is_none());
    assert!(shell.items.tab(tab).is_none());
    assert_eq!(panel_layout(&layouts), None);
    assert_eq!(last_plan(&engine), OverlayPlan::default());
    assert_eq!(
        shell.operation_web_panel_hide().outcome,
        OperationOutcome::NoOp
    );
}

#[test]
fn showing_another_panel_replaces_the_first_and_ends_its_page() {
    let (mut shell, _engine, _screen, _layouts, _first) = with_page();
    shell.operation_web_panel_show("https://example.org/one", slot());
    let one = shell.web_panel_tab().unwrap();
    shell.operation_web_panel_show("https://example.net/two", slot());
    let two = shell.web_panel_tab().unwrap();
    assert_ne!(one, two);
    assert!(shell.items.tab(one).is_none());
}

#[test]
fn a_panel_is_refused_for_a_bad_address_a_bad_slot_or_an_engine_without_overlays() {
    let (mut shell, engine, _screen, _layouts, _first) = with_page();
    for url in [
        "javascript:alert(1)",
        "file:///c:/x",
        "https://u:p@example.org/",
        "nope",
        "",
    ] {
        let refused = shell.operation_web_panel_show(url, slot());
        assert_eq!(refused.outcome, OperationOutcome::Rejected, "{url}");
        assert!(shell.web_panel_tab().is_none());
    }
    let refused = shell.operation_web_panel_show(
        "https://example.org/",
        Rect::new(f64::NAN, 0.0, 300.0, 300.0),
    );
    assert_eq!(refused.outcome, OperationOutcome::Rejected);
    engine
        .overlays_unsupported
        .store(true, std::sync::atomic::Ordering::Release);
    let refused = shell.operation_web_panel_show("https://example.org/", slot());
    assert_eq!(refused.outcome, OperationOutcome::Rejected);
    assert!(shell.web_panel_tab().is_none());
}

#[test]
fn a_panel_and_a_glance_stack_with_the_glance_on_top() {
    let (mut shell, engine, _screen, _layouts, first) = with_page();
    shell.operation_web_panel_show("https://example.org/chat", slot());
    let panel = shell.web_panel_tab().unwrap();
    shell.on_glance_requested(first, "https://example.net/article");
    let glance = shell.glance_tab().unwrap();
    let plan = last_plan(&engine);
    let order: Vec<ItemId> = plan.leaves.iter().map(|leaf| leaf.item).collect();
    assert_eq!(order, vec![panel, glance], "bottom to top");
    assert!(plan.scrim);
}

#[test]
fn a_panel_stays_across_tab_switches_and_leaves_with_its_profile() {
    let (mut shell, engine, screen, _layouts, _first) = with_page();
    shell.operation_web_panel_show("https://example.org/chat", slot());
    let panel = shell.web_panel_tab().unwrap();
    shell.handle(Command::Open);
    let second = active_id(&screen);
    assert_eq!(shell.web_panel_tab(), Some(panel), "a new tab keeps it");
    assert_eq!(last_plan(&engine).leaves[0].item, panel);
    shell.handle(Command::Activate(second));
    assert_eq!(shell.web_panel_tab(), Some(panel));
    // A panel belongs to the profile that pinned it.
    shell.overlay.panel.as_mut().unwrap().profile = ProfileId::generate();
    shell.maintain_views();
    assert!(shell.web_panel_tab().is_none());
    assert!(shell.items.tab(panel).is_none());
}

#[test]
fn a_page_that_opens_a_window_from_a_panel_opens_a_tab_in_front() {
    let (mut shell, _engine, screen, _layouts, _first) = with_page();
    shell.operation_web_panel_show("https://example.org/chat", slot());
    let panel = shell.web_panel_tab().unwrap();
    let before = last(&screen).tabs.len();
    shell.handle(Command::Engine(EngineEvent::NewWindowRequested {
        id: panel,
        url: "https://example.net/next".into(),
    }));
    assert_eq!(last(&screen).tabs.len(), before + 1);
    assert_eq!(shell.web_panel_tab(), Some(panel));
}
