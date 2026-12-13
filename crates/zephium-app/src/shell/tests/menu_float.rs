use super::*;

fn floats(engine: &FakeEngine) -> Vec<(WindowId, Vec<Rect>)> {
    engine.menu_floats.lock().unwrap().clone()
}

fn booted() -> (Shell, Arc<FakeEngine>, WindowId) {
    let (mut shell, engine, _) = setup();
    shell.handle(Command::Bootstrap);
    let window = shell.windows.focused().unwrap().id;
    (shell, engine, window)
}

#[test]
fn the_open_menus_of_the_focused_window_are_forwarded_to_the_engine() {
    let (mut shell, engine, window) = booted();
    let menu = Rect::new(40.0, 60.0, 220.0, 300.0);
    let sub = Rect::new(264.0, 100.0, 200.0, 120.0);
    shell.handle(Command::FloatChromeMenus(vec![menu, sub]));
    assert_eq!(floats(&engine), vec![(window, vec![menu, sub])]);
    assert!(shell.windows.focused().unwrap().menus_floating);

    shell.handle(Command::FloatChromeMenus(Vec::new()));
    assert_eq!(floats(&engine).last().unwrap(), &(window, Vec::new()));
    assert!(!shell.windows.focused().unwrap().menus_floating);
}

#[test]
fn closing_a_menu_that_never_floated_asks_nothing_of_the_engine() {
    let (mut shell, engine, _) = booted();
    shell.handle(Command::FloatChromeMenus(Vec::new()));
    assert!(floats(&engine).is_empty());
}

#[test]
fn only_four_rectangles_are_kept() {
    let (mut shell, engine, window) = booted();
    let menus: Vec<Rect> = (0..7)
        .map(|n| Rect::new(10.0 * f64::from(n), 10.0, 50.0, 50.0))
        .collect();
    shell.handle(Command::FloatChromeMenus(menus.clone()));
    assert_eq!(floats(&engine), vec![(window, menus[..4].to_vec())]);
}

#[test]
fn rectangles_that_are_not_rectangles_on_screen_are_dropped() {
    let (mut shell, engine, window) = booted();
    let good = Rect::new(10.0, 10.0, 100.0, 100.0);
    shell.handle(Command::FloatChromeMenus(vec![
        Rect {
            x: f64::NAN,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        },
        Rect {
            x: 0.0,
            y: 0.0,
            width: f64::INFINITY,
            height: 10.0,
        },
        Rect::new(5.0, 5.0, 0.0, 40.0),
        Rect::new(5.0, 5.0, 40.0, 0.0),
        // Wholly outside the 1200 x 800 window.
        Rect::new(5000.0, 5.0, 40.0, 40.0),
        good,
    ]));
    assert_eq!(floats(&engine), vec![(window, vec![good])]);
}

#[test]
fn a_menu_reaching_past_the_window_is_cut_to_it() {
    let (mut shell, engine, window) = booted();
    shell.handle(Command::FloatChromeMenus(vec![Rect::new(
        1100.0, 700.0, 300.0, 300.0,
    )]));
    assert_eq!(
        floats(&engine),
        vec![(window, vec![Rect::new(1100.0, 700.0, 100.0, 100.0)])]
    );
}

#[test]
fn a_hidden_window_keeps_no_menu() {
    let (mut shell, engine, window) = booted();
    shell.handle(Command::FloatChromeMenus(vec![Rect::new(
        10.0, 10.0, 100.0, 100.0,
    )]));
    shell.window_visible = false;
    shell.handle(Command::FloatChromeMenus(vec![Rect::new(
        10.0, 10.0, 100.0, 100.0,
    )]));
    assert_eq!(floats(&engine).last().unwrap(), &(window, Vec::new()));
    assert!(!shell.windows.focused().unwrap().menus_floating);
}

#[test]
fn hiding_the_window_or_reloading_the_frame_clears_a_floating_menu() {
    for command in [Command::SetWindowVisible(false), Command::Bootstrap] {
        let (mut shell, engine, window) = booted();
        shell.handle(Command::FloatChromeMenus(vec![Rect::new(
            10.0, 10.0, 100.0, 100.0,
        )]));
        shell.handle(command);
        assert_eq!(floats(&engine).last().unwrap(), &(window, Vec::new()));
        assert!(!shell.windows.focused().unwrap().menus_floating);
    }
}
