use super::*;

fn sleep(shell: &mut Shell, id: ItemId) -> OperationDisposition {
    shell.handle_operation(Command::TabAction {
        id,
        action: TabAction::Sleep,
    })
}

fn setup_two_tabs() -> (Shell, ItemId, ItemId) {
    let (mut shell, _, screen) = setup();
    shell.handle(Command::Bootstrap);
    let first = active_id(&screen);
    navigate_and_commit(&mut shell, first, "example.com");
    shell.handle(Command::Open);
    let second = active_id(&screen);
    navigate_and_commit(&mut shell, second, "github.com");
    (shell, first, second)
}

#[test]
fn a_background_tab_put_to_sleep_goes_dormant_at_once() {
    let (mut shell, first, _) = setup_two_tabs();
    shell.residency.freeze_shows_asleep = true;
    let disposition = sleep(&mut shell, first);
    assert_eq!(disposition.outcome, OperationOutcome::Applied);
    // Like automatic sleep, a hidden page past the warm set is first checked
    // for an unload; a page that must keep its state is frozen instead.
    while shell.residency.discard_probes.contains_key(&first) {
        let (id, probe) = first_probing_discard(&shell);
        shell.handle(Command::Engine(EngineEvent::DiscardSafety {
            id,
            probe,
            can_discard: false,
        }));
    }
    assert!(shell.residency.dormant_sent.contains(&first));
    assert!(shell.shows_frozen(first));

    let second_try = sleep(&mut shell, first);
    assert_eq!(second_try.outcome, OperationOutcome::NoOp);
    assert_eq!(second_try.reason, OperationReason::StateUnchanged);
}

#[test]
fn the_tab_in_front_and_a_shown_split_pane_are_refused() {
    let (mut shell, first, second) = setup_two_tabs();
    let front = sleep(&mut shell, second);
    assert_eq!(front.outcome, OperationOutcome::Rejected);
    assert!(!shell.residency.dormant_sent.contains(&second));

    shell.handle(Command::SplitWith {
        other: first,
        axis: Axis::Row,
    });
    let split = sleep(&mut shell, first);
    assert_eq!(split.outcome, OperationOutcome::Rejected);
}

#[test]
fn sound_kept_awake_sites_and_sleep_off_refuse() {
    let (mut shell, first, _) = setup_two_tabs();
    shell.handle(Command::Engine(EngineEvent::AudioChanged {
        id: first,
        audible: true,
    }));
    assert_eq!(sleep(&mut shell, first).outcome, OperationOutcome::Rejected);

    shell.silence_tab_audio(first);
    shell.residency.sleeping = false;
    assert_eq!(sleep(&mut shell, first).outcome, OperationOutcome::Rejected);

    shell.residency.sleeping = true;
    assert_eq!(sleep(&mut shell, first).outcome, OperationOutcome::Applied);
}

#[test]
fn opening_a_tab_put_to_sleep_wakes_it_and_forgets_the_request() {
    let (mut shell, first, _) = setup_two_tabs();
    assert_eq!(sleep(&mut shell, first).outcome, OperationOutcome::Applied);

    shell.handle(Command::Activate(first));
    assert!(!shell.residency.sleep_now.contains(&first));
    assert!(!shell.residency.dormant_sent.contains(&first));
}

#[test]
fn an_unknown_or_out_of_scope_tab_is_refused() {
    let (mut shell, _, _) = setup_two_tabs();
    assert_eq!(
        sleep(&mut shell, ItemId::generate()).outcome,
        OperationOutcome::Rejected
    );
}
