//! Fork (T-949): tab groups of the focused space's open tabs.
//!
//! A group is a named folder in the Today section (see
//! `zephium_core::items`). The shell owns which tabs sit in it and its name;
//! the frame remembers each group's colour and whether it is folded, as
//! presentation. Every command names tabs by id and is checked against the
//! focused window's profile and space, as every other tab command is.

use super::*;
use crate::GroupCommand;
use zephium_core::items::group_name;

/// Most tabs one command may name; the session holds far fewer open tabs.
const MAX_GROUP_COMMAND_TABS: usize = 256;

fn rejected(reason: OperationReason) -> OperationDisposition {
    operation_result(OperationOutcome::Rejected, reason)
}

impl Shell {
    pub(super) fn operation_group(&mut self, command: GroupCommand) -> OperationDisposition {
        if !self.bootstrapped {
            return rejected(OperationReason::NoFocusedWindow);
        }
        let Some((profile, space)) = self
            .windows
            .focused()
            .map(|window| (window.profile, window.space))
        else {
            return rejected(OperationReason::NoFocusedWindow);
        };
        if self.profile_deletion_quarantines(profile) {
            return rejected(OperationReason::InvalidScope);
        }
        match command {
            GroupCommand::Create { tabs, name } => self.create_group(profile, space, tabs, &name),
            GroupCommand::Rename { group, name } => {
                if !self.group_in_scope(group, space) {
                    return rejected(OperationReason::InvalidScope);
                }
                if group_name(&name).is_none() {
                    return rejected(OperationReason::InvalidInput);
                }
                if !self.items.rename_group(group, &name) {
                    return operation_result(
                        OperationOutcome::NoOp,
                        OperationReason::StateUnchanged,
                    );
                }
                crate::diagnostic!("tab groups: renamed");
                mutation_result(self.commit(Vec::new()))
            }
            GroupCommand::Ungroup(group) => {
                if !self.group_in_scope(group, space) {
                    return rejected(OperationReason::InvalidScope);
                }
                let members = self.items.children(group).len();
                if !self.items.ungroup(group) {
                    return rejected(OperationReason::InvalidInput);
                }
                crate::diagnostic!("tab groups: ungrouped members={members}");
                mutation_result(self.commit(Vec::new()))
            }
            GroupCommand::Close(group) => {
                if !self.group_in_scope(group, space) {
                    return rejected(OperationReason::InvalidScope);
                }
                let members = self.items.children(group).to_vec();
                crate::diagnostic!("tab groups: closing members={}", members.len());
                let mut native = NativeWork::default();
                for tab in members {
                    native.merge(self.close(tab));
                }
                mutation_result(native)
            }
            GroupCommand::MoveTab { tab, group, before } => {
                self.move_tab_to_group(tab, group, before)
            }
        }
    }

    /// The group exists in the focused space's open tabs.
    fn group_in_scope(&self, group: ItemId, space: SpaceId) -> bool {
        self.items.is_group(group)
            && matches!(
                self.items.get(group).map(|item| item.placement),
                Some(Placement::Space { space: owner, section: SpaceSection::Today }) if owner == space
            )
    }

    fn create_group(
        &mut self,
        profile: ProfileId,
        space: SpaceId,
        tabs: Vec<ItemId>,
        name: &str,
    ) -> OperationDisposition {
        if tabs.is_empty() || tabs.len() > MAX_GROUP_COMMAND_TABS {
            return rejected(OperationReason::InvalidInput);
        }
        if group_name(name).is_none() {
            return rejected(OperationReason::InvalidInput);
        }
        if !tabs
            .iter()
            .all(|tab| self.item_in_scope(*tab, profile, space))
        {
            return rejected(OperationReason::InvalidScope);
        }
        let mut tabs = tabs;
        for tab in tabs.clone() {
            for partner in self.split_partners(tab) {
                if !tabs.contains(&partner) {
                    tabs.push(partner);
                }
            }
        }
        if tabs.len() > MAX_GROUP_COMMAND_TABS {
            return rejected(OperationReason::InvalidInput);
        }
        for _ in 0..8 {
            let group = ItemId::generate();
            if self.items.get(group).is_some() {
                continue;
            }
            return if self.items.create_group(group, name, &tabs) {
                crate::diagnostic!("tab groups: created members={}", tabs.len());
                mutation_result(self.commit(Vec::new()))
            } else {
                // Not open tabs of one section, or the item limit.
                crate::diagnostic!("tab groups: create refused members={}", tabs.len());
                rejected(OperationReason::InvalidInput)
            };
        }
        rejected(OperationReason::ItemLimitReached)
    }

    fn move_tab_to_group(
        &mut self,
        tab: ItemId,
        group: Option<ItemId>,
        before: Option<ItemId>,
    ) -> OperationDisposition {
        if !self.item_in_focused_scope(tab) {
            return rejected(OperationReason::InvalidScope);
        }
        let Some(space) = self.windows.focused().map(|window| window.space) else {
            return rejected(OperationReason::NoFocusedWindow);
        };
        let moved = match group {
            Some(group) => {
                if !self.group_in_scope(group, space) {
                    return rejected(OperationReason::InvalidScope);
                }
                // Already the last tab of that group: nothing to move.
                if before.is_none()
                    && self.items.children(group).last() == Some(&tab)
                    && self
                        .split_partners(tab)
                        .iter()
                        .all(|partner| self.items.group_of(*partner) == Some(group))
                {
                    return operation_result(
                        OperationOutcome::NoOp,
                        OperationReason::StateUnchanged,
                    );
                }
                self.items.move_tab_to_group(tab, group, before)
            }
            None => {
                if self.items.group_of(tab).is_none() {
                    return operation_result(
                        OperationOutcome::NoOp,
                        OperationReason::StateUnchanged,
                    );
                }
                self.items.leave_group(tab, before)
            }
        };
        if !moved {
            return rejected(OperationReason::InvalidInput);
        }
        self.keep_split_together(tab);
        crate::diagnostic!("tab groups: moved joined={}", group.is_some());
        mutation_result(self.commit(Vec::new()))
    }

    /// A drop onto a member of a group joins that group, before the member.
    /// Returns the group when `before` names a group's member and `tab` is an
    /// open tab of the same section, so the drop path can hand it on.
    pub(super) fn group_of_drop_target(
        &self,
        tab: ItemId,
        before: Option<ItemId>,
    ) -> Option<(ItemId, ItemId)> {
        let target = before?;
        let group = self.items.group_of(target)?;
        let same_section = self
            .items
            .get(tab)
            .zip(self.items.get(group))
            .is_some_and(|(item, group)| item.tab().is_some() && item.placement == group.placement);
        same_section.then_some((group, target))
    }

    /// Fork (T-967): the other tabs of the focused window's split with `tab`,
    /// in pane order, that sit in `tab`'s own section. Empty when `tab` is not
    /// in the split.
    fn split_partners(&self, tab: ItemId) -> Vec<ItemId> {
        let Some(tree) = self
            .windows
            .focused()
            .and_then(|window| window.splits.as_ref())
        else {
            return Vec::new();
        };
        if !tree.contains(tab) {
            return Vec::new();
        }
        let placement = self.items.get(tab).map(|item| item.placement);
        tree.tabs()
            .into_iter()
            .filter(|id| *id != tab && self.items.get(*id).map(|item| item.placement) == placement)
            .collect()
    }

    fn next_sibling(&self, id: ItemId) -> Option<ItemId> {
        let item = self.items.get(id)?;
        let siblings = match self.items.group_of(id) {
            Some(group) => self.items.children(group),
            None => self.items.roots(item.placement),
        };
        siblings
            .get(siblings.iter().position(|x| *x == id)? + 1)
            .copied()
    }

    /// Fork (T-967): a split is drawn as one row only while its tabs share one
    /// place in the tree, so after `tab` moved its split partners follow it,
    /// right after it, in pane order. Returns how many moved.
    pub(super) fn keep_split_together(&mut self, tab: ItemId) -> usize {
        let Some(placement) = self.items.get(tab).map(|item| item.placement) else {
            return 0;
        };
        let group = self.items.group_of(tab);
        let mut after = tab;
        let mut moved = 0;
        for partner in self.split_partners(tab) {
            if self.items.group_of(partner) == group {
                after = partner;
                continue;
            }
            let before = self.next_sibling(after);
            let ok = match group {
                Some(group) => self.items.move_tab_to_group(partner, group, before),
                None => self.items.move_tab_to_root(partner, placement, before),
            };
            if ok {
                moved += 1;
                after = partner;
            }
        }
        if moved > 0 {
            crate::diagnostic!("tab groups: split partners moved={moved}");
        }
        moved
    }
}
