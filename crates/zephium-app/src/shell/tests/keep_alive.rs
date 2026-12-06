//! Fork: Essentials kept running in the background (`essentials.keep_alive`).
use super::*;

const KEY: &str = "essentials.keep_alive";

fn essential(shell: &mut Shell, id: ItemId) {
    let outcome = shell.handle_operation(Command::SetTabEssential {
        id,
        essential: true,
        before: None,
    });
    assert_ne!(outcome.outcome, OperationOutcome::Rejected);
}

fn keep(shell: &mut Shell, id: ItemId, keep: bool) -> OperationDisposition {
    shell.handle_operation(Command::SetEssentialKeepAlive { id, keep })
}

/// Opens a tab on `host`, moves it into the Essentials and returns it.
fn open_essential(shell: &mut Shell, screen: &Screen, host: &str) -> ItemId {
    shell.handle(Command::Open);
    let id = active_id(screen);
    navigate_and_commit(shell, id, host);
    essential(shell, id);
    id
}

#[test]
fn keep_alive_marks_persist_toggle_and_stop_at_four() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let hosts = [
        "teams.example",
        "chat.example",
        "mail.example",
        "work.example",
        "fifth.example",
    ];
    let ids: Vec<ItemId> = hosts
        .iter()
        .map(|host| open_essential(&mut shell, &screen, host))
        .collect();

    for id in &ids[..4] {
        let marked = keep(&mut shell, *id, true);
        assert_eq!(marked.outcome, OperationOutcome::Deferred);
    }
    assert_eq!(
        store.app_setting(KEY).as_deref(),
        Some("teams.example\nchat.example\nmail.example\nwork.example")
    );
    assert_eq!(shell.residency.keep_alive.len(), 4);

    // The fifth is refused with a stable reason and nothing changes.
    let fifth = keep(&mut shell, ids[4], true);
    assert_eq!(fifth.outcome, OperationOutcome::Rejected);
    assert_eq!(fifth.reason, OperationReason::ItemLimitReached);
    assert_eq!(shell.residency.keep_alive.len(), 4);
    assert_eq!(
        store.app_setting(KEY).as_deref(),
        Some("teams.example\nchat.example\nmail.example\nwork.example")
    );

    // Repeating a choice changes nothing; letting one go frees a slot.
    assert_eq!(
        keep(&mut shell, ids[0], true).outcome,
        OperationOutcome::NoOp
    );
    assert_eq!(
        keep(&mut shell, ids[4], false).outcome,
        OperationOutcome::NoOp
    );
    assert_eq!(
        keep(&mut shell, ids[0], false).outcome,
        OperationOutcome::Deferred
    );
    assert_eq!(
        keep(&mut shell, ids[4], true).outcome,
        OperationOutcome::Deferred
    );
    assert_eq!(
        store.app_setting(KEY).as_deref(),
        Some("chat.example\nmail.example\nwork.example\nfifth.example")
    );

    // The marks survive a restart of the shell.
    let (restarted, _, _) = setup_with(store);
    assert_eq!(
        restarted.residency.keep_alive,
        [
            "chat.example",
            "mail.example",
            "work.example",
            "fifth.example"
        ]
    );
}

#[test]
fn keep_alive_only_applies_to_essentials_of_the_focused_regular_space() {
    let (mut shell, _engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Open);
    let today = active_id(&screen);
    navigate_and_commit(&mut shell, today, "today.example");

    // A tab that is not an Essential, an unknown tab and a page without a
    // site cannot be marked.
    assert_eq!(
        keep(&mut shell, today, true).outcome,
        OperationOutcome::Rejected
    );
    assert_eq!(
        keep(&mut shell, ItemId::from(987_654), true).outcome,
        OperationOutcome::Rejected
    );
    assert!(shell.residency.keep_alive.is_empty());

    // The exemption follows the mark, not the host alone: the same host in a
    // Today tab is never exempt.
    let kept = open_essential(&mut shell, &screen, "teams.example");
    assert_eq!(
        keep(&mut shell, kept, true).outcome,
        OperationOutcome::Deferred
    );
    assert!(shell.keep_alive_essential(kept));
    shell.handle(Command::Open);
    let twin = active_id(&screen);
    navigate_and_commit(&mut shell, twin, "teams.example");
    assert!(!shell.keep_alive_essential(twin));

    // An unfitting stored value is ignored whole.
    shell.handle(Command::SetAppSetting {
        key: KEY.into(),
        value: "a.example\nb.example\nc.example\nd.example\ne.example".into(),
    });
    assert!(shell
        .residency
        .keep_alive
        .contains(&"teams.example".to_owned()));
    assert_eq!(shell.residency.keep_alive.len(), 1);
}

#[test]
fn a_private_window_never_keeps_an_essential_running() {
    let (mut shell, _engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Open);
    let regular = active_id(&screen);
    navigate_and_commit(&mut shell, regular, "teams.example");
    essential(&mut shell, regular);
    assert_eq!(
        keep(&mut shell, regular, true).outcome,
        OperationOutcome::Deferred
    );

    shell.handle(Command::Run("window.newPrivate".into()));
    let private = active_id(&screen);
    navigate_and_commit(&mut shell, private, "teams.example");
    assert!(shell.incognito_profile(shell.windows.focused().unwrap().profile));
    assert_eq!(
        keep(&mut shell, private, true).outcome,
        OperationOutcome::Rejected
    );
    essential(&mut shell, private);
    assert!(!shell.keep_alive_essential(private));
}

#[test]
fn a_kept_running_essential_is_not_put_to_sleep_or_discarded() {
    let (mut shell, _engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let first = active_id(&screen);
    navigate_and_commit(&mut shell, first, "plain.example");
    let kept = open_essential(&mut shell, &screen, "teams.example");
    shell.handle(Command::Open);
    let warm = active_id(&screen);
    navigate_and_commit(&mut shell, warm, "warm.example");
    shell.handle(Command::Open);
    let active = active_id(&screen);
    navigate_and_commit(&mut shell, active, "active.example");
    shell.residency.warm_view_limit = 1;
    shell.residency.live_view_pressure_limit = 1;
    shell.residency.dormant_min = std::time::Duration::ZERO;

    // Without the mark the Essential is as sleepy as any other hidden page.
    shell.handle(Command::Tick);
    assert!(shell.residency.discard_probes.contains_key(&kept));
    assert!(shell.residency.discard_probes.contains_key(&first));
    assert!(shell.residency.discard_probes.contains_key(&warm));

    // Marking it cancels its probe; the other hidden pages are treated as
    // before.
    assert_eq!(
        keep(&mut shell, kept, true).outcome,
        OperationOutcome::Deferred
    );
    shell.handle(Command::Tick);
    assert!(!shell.residency.dormant_sent.contains(&kept));
    assert!(!shell.residency.discard_probes.contains_key(&kept));
    assert!(shell.residency.discard_probes.contains_key(&first));

    // A late positive safety answer cannot close it either, even under
    // critical memory pressure.
    shell.handle(Command::SetMemoryPressure(
        zephium_core::ports::engine::MemoryPressure::Critical,
    ));
    shell.handle(Command::Tick);
    assert!(!shell.residency.discard_probes.contains_key(&kept));
    assert!(shell.items.tab(kept).unwrap().has_view());

    // Letting it go makes it an ordinary page again.
    assert_eq!(
        keep(&mut shell, kept, false).outcome,
        OperationOutcome::Deferred
    );
    assert!(!shell.keep_alive_essential(kept));
}
