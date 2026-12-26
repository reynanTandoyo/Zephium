//! Fork (T-1247): what each captured picture was asked for.

use super::work_pane::setup_with_layout_sink;
use super::*;
use zephium_ipc::ScreenshotModeView::{Region, Visible};

fn run(shell: &mut Shell, command: &str) {
    shell.handle(Command::Run(command.into()));
}

#[test]
fn a_slow_full_page_never_takes_the_kind_of_a_later_capture() {
    let (mut shell, _engine, screen, _layouts) = setup_with_layout_sink();
    shell.handle(Command::Bootstrap);
    let tab = active_id(&screen);
    run(&mut shell, "page.screenshot.full");
    run(&mut shell, "page.screenshot.region");
    run(&mut shell, "page.screenshot.visible");
    // The full page answers with its own mark and takes none of these.
    shell.handle(Command::Engine(EngineEvent::Captured {
        id: tab,
        full: true,
        png: Vec::new(),
    }));
    assert_eq!(shell.take_pending_screenshot(tab), Region);
    assert_eq!(shell.take_pending_screenshot(tab), Visible);
    assert!(shell.pending_screenshot.is_empty());
}

#[test]
fn a_refused_capture_and_a_crash_leave_nothing_waiting() {
    let (mut shell, engine, screen, _layouts) = setup_with_layout_sink();
    shell.handle(Command::Bootstrap);
    let tab = active_id(&screen);
    engine
        .reject_native_dispatch
        .store(true, std::sync::atomic::Ordering::Release);
    run(&mut shell, "page.screenshot.region");
    assert_eq!(shell.take_pending_screenshot(tab), Visible);

    engine
        .reject_native_dispatch
        .store(false, std::sync::atomic::Ordering::Release);
    run(&mut shell, "page.screenshot.region");
    shell.on_crashed(tab);
    assert!(!shell.pending_screenshot.contains_key(&tab));
}
