//! Fork (T-949): tab groups of the focused space's open tabs.

use super::*;
use crate::{GroupCommand, SpaceCommand};
use zephium_ipc::SidebarNodeKindView;

fn run(shell: &mut Shell, command: GroupCommand) -> OperationDisposition {
    shell.handle_operation(Command::Space(Box::new(SpaceCommand::Group(command))))
}

/// A mutation that took effect: applied, or deferred while native work follows
/// (the fake engine schedules a relayout for every committed change).
fn changed(result: &OperationDisposition) -> bool {
    matches!(
        result.outcome,
        OperationOutcome::Applied | OperationOutcome::Deferred
    )
}

/// The Today section as projected: `(id, parent, folder name)` in order.
fn today(screen: &Screen) -> Vec<(ItemId, Option<ItemId>, Option<String>)> {
    last(screen)
        .nodes
        .iter()
        .filter(|node| node.section == SidebarSectionView::Today)
        .map(|node| {
            let name = match &node.kind {
                SidebarNodeKindView::Folder { name } => Some(name.clone()),
                SidebarNodeKindView::Tab { .. } => None,
            };
            (
                ItemId::parse(&node.id).unwrap(),
                node.parent_id.as_deref().and_then(ItemId::parse),
                name,
            )
        })
        .collect()
}

fn tab_order(screen: &Screen) -> Vec<ItemId> {
    today(screen)
        .into_iter()
        .filter(|(_, _, name)| name.is_none())
        .map(|(id, _, _)| id)
        .collect()
}

fn group_id(screen: &Screen) -> ItemId {
    today(screen)
        .into_iter()
        .find_map(|(id, _, name)| name.map(|_| id))
        .expect("a group is projected")
}

/// Four open tabs in order; returns them.
fn four(shell: &mut Shell, screen: &Screen) -> [ItemId; 4] {
    shell.handle(Command::Bootstrap);
    let first = active_id(screen);
    let mut ids = vec![first];
    for _ in 0..3 {
        shell.handle(Command::Run("tab.new".into()));
        ids.push(active_id(screen));
    }
    assert_eq!(tab_order(screen), ids);
    [ids[0], ids[1], ids[2], ids[3]]
}

#[test]
fn a_group_made_of_two_tabs_takes_their_place_and_keeps_them_open() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = four(&mut shell, &screen);

    let made = run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![third, second],
            name: "  Research ".into(),
        },
    );
    assert!(changed(&made), "{:?}", made.outcome);

    let group = group_id(&screen);
    assert_eq!(
        today(&screen),
        vec![
            (first, None, None),
            (group, None, Some("Research".into())),
            (second, Some(group), None),
            (third, Some(group), None),
            (fourth, None, None),
        ]
    );
    // The tabs stay open: their order for the keyboard and the window is the
    // sidebar's, groups opened in place.
    assert_eq!(tab_order(&screen), vec![first, second, third, fourth]);
}

#[test]
fn a_group_request_that_is_not_whole_changes_nothing() {
    let (mut shell, _engine, screen) = setup();
    let [first, ..] = four(&mut shell, &screen);
    let before = today(&screen);

    for (command, outcome) in [
        (
            GroupCommand::Create {
                tabs: vec![],
                name: "A".into(),
            },
            OperationOutcome::Rejected,
        ),
        (
            GroupCommand::Create {
                tabs: vec![first],
                name: "   ".into(),
            },
            OperationOutcome::Rejected,
        ),
        (
            GroupCommand::Create {
                tabs: vec![first, ItemId::from(404)],
                name: "A".into(),
            },
            OperationOutcome::Rejected,
        ),
        (
            GroupCommand::Create {
                tabs: vec![first; 3],
                name: "A".into(),
            },
            OperationOutcome::Rejected,
        ),
        (
            GroupCommand::Rename {
                group: first,
                name: "A".into(),
            },
            OperationOutcome::Rejected,
        ),
        (GroupCommand::Ungroup(first), OperationOutcome::Rejected),
        (GroupCommand::Close(first), OperationOutcome::Rejected),
        (
            GroupCommand::MoveTab {
                tab: first,
                group: Some(ItemId::from(404)),
                before: None,
            },
            OperationOutcome::Rejected,
        ),
    ] {
        let result = run(&mut shell, command.clone());
        assert_eq!(result.outcome, outcome, "{command:?}");
        assert_eq!(today(&screen), before, "{command:?}");
    }
}

#[test]
fn a_group_is_renamed_and_dissolved_in_place() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = four(&mut shell, &screen);
    run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![second, third],
            name: "Work".into(),
        },
    );
    let group = group_id(&screen);

    let renamed = run(
        &mut shell,
        GroupCommand::Rename {
            group,
            name: "Reading list".into(),
        },
    );
    assert!(changed(&renamed), "{:?}", renamed.outcome);
    assert_eq!(
        today(&screen)[1],
        (group, None, Some("Reading list".into()))
    );
    let again = run(
        &mut shell,
        GroupCommand::Rename {
            group,
            name: "Reading list".into(),
        },
    );
    assert_eq!(again.outcome, OperationOutcome::NoOp);
    let blank = run(
        &mut shell,
        GroupCommand::Rename {
            group,
            name: " ".into(),
        },
    );
    assert_eq!(blank.outcome, OperationOutcome::Rejected);

    let ungrouped = run(&mut shell, GroupCommand::Ungroup(group));
    assert!(changed(&ungrouped), "{:?}", ungrouped.outcome);
    assert_eq!(
        today(&screen),
        vec![
            (first, None, None),
            (second, None, None),
            (third, None, None),
            (fourth, None, None),
        ]
    );
}

#[test]
fn closing_a_group_closes_its_tabs_and_the_group_with_them() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = four(&mut shell, &screen);
    run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![second, third],
            name: "Work".into(),
        },
    );
    let group = group_id(&screen);
    shell.handle(Command::Activate(first));

    let closed = run(&mut shell, GroupCommand::Close(group));
    assert!(changed(&closed), "{:?}", closed.outcome);
    assert_eq!(tab_order(&screen), vec![first, fourth]);
    assert!(today(&screen).iter().all(|(_, _, name)| name.is_none()));
}

#[test]
fn a_group_goes_when_its_last_tab_is_closed_or_moved_out() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = four(&mut shell, &screen);
    run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![second, third],
            name: "Work".into(),
        },
    );
    shell.handle(Command::Activate(first));

    shell.handle(Command::Close(second));
    assert!(today(&screen).iter().any(|(_, _, name)| name.is_some()));
    shell.handle(Command::Close(third));
    assert_eq!(
        today(&screen),
        vec![(first, None, None), (fourth, None, None)]
    );

    run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![fourth],
            name: "Solo".into(),
        },
    );
    let group = group_id(&screen);
    let out = run(
        &mut shell,
        GroupCommand::MoveTab {
            tab: fourth,
            group: None,
            before: None,
        },
    );
    assert!(changed(&out), "{:?}", out.outcome);
    assert_eq!(
        today(&screen),
        vec![(first, None, None), (fourth, None, None)]
    );
    assert!(today(&screen).iter().all(|(id, _, _)| *id != group));
}

#[test]
fn a_tab_moves_into_a_group_and_out_again_right_after_it() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = four(&mut shell, &screen);
    run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![second, third],
            name: "Work".into(),
        },
    );
    let group = group_id(&screen);

    let joined = run(
        &mut shell,
        GroupCommand::MoveTab {
            tab: first,
            group: Some(group),
            before: Some(third),
        },
    );
    assert!(changed(&joined), "{:?}", joined.outcome);
    assert_eq!(
        today(&screen)
            .into_iter()
            .filter(|(_, parent, _)| *parent == Some(group))
            .map(|(id, _, _)| id)
            .collect::<Vec<_>>(),
        vec![second, first, third]
    );

    let same = run(
        &mut shell,
        GroupCommand::MoveTab {
            tab: first,
            group: Some(group),
            before: None,
        },
    );
    // Moving to the end of its own group is a move, not a no-op.
    assert!(changed(&same), "{:?}", same.outcome);
    let stay = run(
        &mut shell,
        GroupCommand::MoveTab {
            tab: first,
            group: Some(group),
            before: None,
        },
    );
    assert_eq!(stay.outcome, OperationOutcome::NoOp);

    let out = run(
        &mut shell,
        GroupCommand::MoveTab {
            tab: second,
            group: None,
            before: None,
        },
    );
    assert!(changed(&out), "{:?}", out.outcome);
    assert_eq!(
        today(&screen)
            .into_iter()
            .map(|(id, parent, _)| (id, parent))
            .collect::<Vec<_>>(),
        vec![
            (group, None),
            (third, Some(group)),
            (first, Some(group)),
            (second, None),
            (fourth, None),
        ]
    );
    let nowhere = run(
        &mut shell,
        GroupCommand::MoveTab {
            tab: fourth,
            group: None,
            before: None,
        },
    );
    assert_eq!(nowhere.outcome, OperationOutcome::NoOp);
}

#[test]
fn dropping_a_tab_on_a_member_joins_the_group_and_dropping_elsewhere_leaves_it() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = four(&mut shell, &screen);
    run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![second, third],
            name: "Work".into(),
        },
    );
    let group = group_id(&screen);

    // The drag path: a drop before a member is a drop into its group.
    shell.handle(Command::SetTabEssential {
        id: fourth,
        essential: false,
        before: Some(third),
    });
    let parents: Vec<_> = today(&screen)
        .into_iter()
        .map(|(id, parent, _)| (id, parent))
        .collect();
    assert_eq!(
        parents,
        vec![
            (first, None),
            (group, None),
            (second, Some(group)),
            (fourth, Some(group)),
            (third, Some(group)),
        ]
    );

    // A drop before a top-level tab takes the tab out of its group.
    shell.handle(Command::SetTabEssential {
        id: fourth,
        essential: false,
        before: Some(first),
    });
    assert_eq!(tab_order(&screen), vec![fourth, first, second, third]);
    assert!(today(&screen)
        .iter()
        .any(|(id, parent, _)| *id == fourth && parent.is_none()));
}

#[test]
fn closing_other_tabs_or_those_below_reaches_into_groups() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = four(&mut shell, &screen);
    run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![second, third],
            name: "Work".into(),
        },
    );
    shell.handle(Command::Activate(first));

    shell.handle(Command::TabAction {
        id: first,
        action: crate::TabAction::CloseBelow,
    });
    assert_eq!(tab_order(&screen), vec![first]);
    assert!(today(&screen).iter().all(|(_, _, name)| name.is_none()));
    let _ = fourth;
}

#[test]
fn the_tabs_of_a_group_are_open_tabs_for_the_window() {
    let (mut shell, _engine, screen) = setup();
    let [_, second, third, _] = four(&mut shell, &screen);
    run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![second, third],
            name: "Work".into(),
        },
    );
    let profile = shell
        .windows
        .focused()
        .map(|window| window.profile)
        .unwrap();
    let listed: Vec<ItemId> = shell
        .window_tabs(profile)
        .into_iter()
        .map(|tab| tab.id)
        .collect();
    assert!(
        listed.contains(&second) && listed.contains(&third),
        "{listed:?}"
    );
    assert_eq!(listed.len(), 4);
}

fn split_pair(shell: &mut Shell, screen: &Screen) -> [ItemId; 4] {
    let [first, second, third, fourth] = four(shell, screen);
    // Only pages can share a split; a blank new tab cannot.
    navigate_and_commit(shell, second, "example.com");
    navigate_and_commit(shell, third, "github.com");
    shell.handle(Command::Activate(second));
    shell.handle(Command::SplitWith {
        other: third,
        axis: Axis::Row,
    });
    assert!(last(screen).split_group.is_some());
    [first, second, third, fourth]
}

#[test]
fn grouping_one_pane_of_a_split_takes_its_partner_along() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = split_pair(&mut shell, &screen);

    let result = run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![second],
            name: "Work".into(),
        },
    );
    assert!(changed(&result), "{:?}", result.outcome);

    let group = group_id(&screen);
    assert_eq!(
        today(&screen)
            .into_iter()
            .map(|(id, parent, _)| (id, parent))
            .collect::<Vec<_>>(),
        vec![
            (first, None),
            (group, None),
            (second, Some(group)),
            (third, Some(group)),
            (fourth, None),
        ]
    );
    let members = last(&screen)
        .split_group
        .expect("split group remains")
        .members;
    assert!(members.contains(&second.to_string()));
    assert!(members.contains(&third.to_string()));
}

#[test]
fn moving_a_split_pane_into_another_group_or_out_takes_its_partner_along() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = split_pair(&mut shell, &screen);

    let made = run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![first],
            name: "A".into(),
        },
    );
    assert!(changed(&made), "{:?}", made.outcome);
    let a = group_id(&screen);

    let into = run(
        &mut shell,
        GroupCommand::MoveTab {
            tab: second,
            group: Some(a),
            before: None,
        },
    );
    assert!(changed(&into), "{:?}", into.outcome);
    let in_a: Vec<_> = today(&screen)
        .into_iter()
        .filter(|(_, parent, _)| *parent == Some(a))
        .map(|(id, _, _)| id)
        .collect();
    assert_eq!(in_a, vec![first, second, third]);

    let out = run(
        &mut shell,
        GroupCommand::MoveTab {
            tab: third,
            group: None,
            before: None,
        },
    );
    assert!(changed(&out), "{:?}", out.outcome);
    assert_eq!(
        today(&screen)
            .into_iter()
            .map(|(id, parent, _)| (id, parent))
            .collect::<Vec<_>>(),
        vec![
            (a, None),
            (first, Some(a)),
            (third, None),
            (second, None),
            (fourth, None),
        ]
    );
}

#[test]
fn dropping_a_split_pane_on_a_group_member_takes_its_partner_along() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, _fourth] = split_pair(&mut shell, &screen);

    let made = run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![first],
            name: "A".into(),
        },
    );
    assert!(changed(&made), "{:?}", made.outcome);
    let group = group_id(&screen);

    let dropped = shell.handle_operation(Command::SetTabEssential {
        id: second,
        essential: false,
        before: Some(first),
    });
    assert!(changed(&dropped), "{:?}", dropped.outcome);
    let in_group: Vec<_> = today(&screen)
        .into_iter()
        .filter(|(_, parent, _)| *parent == Some(group))
        .map(|(id, _, _)| id)
        .collect();
    assert_eq!(in_group, vec![second, third, first]);
}

#[test]
fn a_tab_that_is_not_split_moves_alone() {
    let (mut shell, _engine, screen) = setup();
    let [first, second, third, fourth] = four(&mut shell, &screen);

    let made = run(
        &mut shell,
        GroupCommand::Create {
            tabs: vec![first],
            name: "A".into(),
        },
    );
    assert!(changed(&made), "{:?}", made.outcome);
    let group = group_id(&screen);

    let moved = run(
        &mut shell,
        GroupCommand::MoveTab {
            tab: second,
            group: Some(group),
            before: None,
        },
    );
    assert!(changed(&moved), "{:?}", moved.outcome);
    assert_eq!(
        today(&screen)
            .into_iter()
            .map(|(id, parent, _)| (id, parent))
            .collect::<Vec<_>>(),
        vec![
            (group, None),
            (first, Some(group)),
            (second, Some(group)),
            (third, None),
            (fourth, None),
        ]
    );
}
