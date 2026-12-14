//! Fork (T-949): tab groups, a light kind of folder.
//!
//! A *group* is a folder that sits directly in a space's Today section and
//! holds open tabs, one level deep. It is stored exactly like any folder (the
//! session format is unchanged, so an older build still opens the session and
//! shows a plain folder). A group's colour and whether it is folded are
//! presentation state the frame remembers; this aggregate owns only which
//! tabs belong to which group, and the group's name.
//!
//! One rule keeps groups light: a group never stays empty. Closing or moving
//! out its last tab dissolves it.

use std::collections::HashSet;

use super::Items;
use crate::ids::ItemId;
use crate::item::{Item, ItemKind, Placement, SpaceSection};

/// Longest group name, in characters. Longer names are cut.
pub const MAX_GROUP_NAME_CHARS: usize = 64;

/// A name for a group: control and bidirectional-override characters removed,
/// trimmed and cut to [`MAX_GROUP_NAME_CHARS`]. `None` when nothing is left,
/// so the caller can say "invalid" instead of storing a blank row.
pub fn group_name(name: &str) -> Option<String> {
    let name: String = crate::session::bounded_name(name.trim(), "")
        .trim()
        .chars()
        .take(MAX_GROUP_NAME_CHARS)
        .collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

impl Items {
    /// Whether `id` is a group: a folder at the top of a Today section.
    pub fn is_group(&self, id: ItemId) -> bool {
        self.items.get(&id).is_some_and(|item| {
            item.parent.is_none()
                && matches!(item.kind, ItemKind::Folder { .. })
                && matches!(
                    item.placement,
                    Placement::Space {
                        section: SpaceSection::Today,
                        ..
                    }
                )
        })
    }

    /// The group a tab sits in, if any.
    pub fn group_of(&self, tab: ItemId) -> Option<ItemId> {
        self.items
            .get(&tab)
            .and_then(|item| item.parent)
            .filter(|parent| self.is_group(*parent))
    }

    /// The open tabs of a placement in sidebar order, groups opened in place.
    pub fn today_order(&self, placement: Placement) -> Vec<ItemId> {
        let mut ordered = Vec::new();
        for root in self.roots(placement) {
            if self
                .items
                .get(root)
                .is_some_and(|item| item.tab().is_some())
            {
                ordered.push(*root);
            } else {
                ordered.extend(
                    self.children(*root)
                        .iter()
                        .copied()
                        .filter(|child| self.items.get(child).is_some_and(|i| i.tab().is_some())),
                );
            }
        }
        ordered
    }

    /// Makes a group named `name` of `members`, in the place the first of them
    /// held. Members are open tabs of one Today section, ungrouped or in
    /// another group; they keep their order. Refused (nothing changes) when a
    /// member is missing, not a tab, in another section, or listed twice, or
    /// when the item limit is reached.
    pub fn create_group(&mut self, group: ItemId, name: &str, members: &[ItemId]) -> bool {
        let Some(name) = group_name(name) else {
            return false;
        };
        let Some(placement) = members
            .first()
            .and_then(|first| self.items.get(first))
            .map(|item| item.placement)
        else {
            return false;
        };
        if !matches!(
            placement,
            Placement::Space {
                section: SpaceSection::Today,
                ..
            }
        ) {
            return false;
        }
        let mut wanted = HashSet::with_capacity(members.len());
        for member in members {
            let ok = self
                .items
                .get(member)
                .is_some_and(|item| item.tab().is_some() && item.placement == placement);
            if !ok || !wanted.insert(*member) {
                return false;
            }
        }
        let ordered: Vec<ItemId> = self
            .today_order(placement)
            .into_iter()
            .filter(|id| wanted.contains(id))
            .collect();
        let roots = self.roots(placement);
        let Some(at) = ordered
            .iter()
            .filter_map(|member| {
                let top = self.items.get(member)?.parent.unwrap_or(*member);
                roots.iter().position(|root| *root == top)
            })
            .min()
        else {
            return false;
        };
        if !self.insert(Item {
            id: group,
            parent: None,
            placement,
            kind: ItemKind::Folder { name },
        }) {
            return false;
        }
        if let Some(roots) = self.roots.get_mut(&placement) {
            roots.retain(|root| *root != group);
            roots.insert(at.min(roots.len()), group);
        }
        for member in ordered {
            self.attach_to_group(member, group, None);
        }
        true
    }

    /// Moves one open tab into a group, before `before` (a member of that
    /// group) or at its end. The tab keeps its native identity. Refused when
    /// the tab is not an open tab of the group's own section, or `before` is
    /// not in the group.
    pub fn move_tab_to_group(
        &mut self,
        tab: ItemId,
        group: ItemId,
        before: Option<ItemId>,
    ) -> bool {
        if !self.is_group(group) || before == Some(tab) {
            return false;
        }
        let Some(group_placement) = self.items.get(&group).map(|item| item.placement) else {
            return false;
        };
        let ok = self
            .items
            .get(&tab)
            .is_some_and(|item| item.tab().is_some() && item.placement == group_placement);
        if !ok {
            return false;
        }
        if before
            .is_some_and(|target| self.items.get(&target).and_then(|i| i.parent) != Some(group))
        {
            return false;
        }
        self.attach_to_group(tab, group, before);
        true
    }

    /// Changes a group's name. `false` when `group` is not a group or the name
    /// is unusable; unchanged names also return `false`.
    pub fn rename_group(&mut self, group: ItemId, name: &str) -> bool {
        let Some(name) = group_name(name) else {
            return false;
        };
        if !self.is_group(group) {
            return false;
        }
        match self.items.get_mut(&group).map(|item| &mut item.kind) {
            Some(ItemKind::Folder { name: current }) if *current != name => {
                *current = name;
                true
            }
            _ => false,
        }
    }

    /// Dissolves a group: its tabs move to the section's top level, in order,
    /// where the group stood.
    pub fn ungroup(&mut self, group: ItemId) -> bool {
        if !self.is_group(group) {
            return false;
        }
        let Some(placement) = self.items.get(&group).map(|item| item.placement) else {
            return false;
        };
        let members = self.children.remove(&group).unwrap_or_default();
        for member in &members {
            if let Some(item) = self.items.get_mut(member) {
                item.parent = None;
            }
        }
        let roots = self.roots.entry(placement).or_default();
        let at = roots
            .iter()
            .position(|root| *root == group)
            .unwrap_or(roots.len());
        roots.retain(|root| *root != group);
        let tail = roots.split_off(at.min(roots.len()));
        roots.extend(members);
        roots.extend(tail);
        self.items.remove(&group);
        true
    }

    /// Takes one tab out of its group and puts it at the top level right
    /// after the group (or before `before`, a top-level item).
    pub fn leave_group(&mut self, tab: ItemId, before: Option<ItemId>) -> bool {
        let Some(group) = self.group_of(tab) else {
            return false;
        };
        let Some(placement) = self.items.get(&tab).map(|item| item.placement) else {
            return false;
        };
        let before = before.or_else(|| {
            let roots = self.roots(placement);
            let at = roots.iter().position(|root| *root == group)?;
            roots.get(at + 1).copied()
        });
        // The shared mover reparents to the top level and dissolves a group
        // this leaves empty.
        self.move_tab_to_root(tab, placement, before)
    }

    /// Removes a dissolved group: no tab is left in it.
    pub(super) fn dissolve_if_empty(&mut self, group: ItemId) {
        if self.is_group(group) && self.children(group).is_empty() {
            self.remove(group);
        }
    }

    fn attach_to_group(&mut self, tab: ItemId, group: ItemId, before: Option<ItemId>) {
        let Some(item) = self.items.get(&tab) else {
            return;
        };
        let old_parent = item.parent;
        let placement = item.placement;
        match old_parent {
            Some(parent) => {
                if let Some(list) = self.children.get_mut(&parent) {
                    list.retain(|member| *member != tab);
                }
            }
            None => {
                if let Some(list) = self.roots.get_mut(&placement) {
                    list.retain(|member| *member != tab);
                }
            }
        }
        let members = self.children.entry(group).or_default();
        let index = before
            .and_then(|before| members.iter().position(|member| *member == before))
            .unwrap_or(members.len());
        members.insert(index, tab);
        if let Some(item) = self.items.get_mut(&tab) {
            item.parent = Some(group);
        }
        if let Some(parent) = old_parent.filter(|parent| *parent != group) {
            self.dissolve_if_empty(parent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::SpaceId;

    fn id(n: u128) -> ItemId {
        ItemId::from(n)
    }

    fn today() -> Placement {
        Placement::Space {
            space: SpaceId::from(1),
            section: SpaceSection::Today,
        }
    }

    fn pinned() -> Placement {
        Placement::Space {
            space: SpaceId::from(1),
            section: SpaceSection::Pinned,
        }
    }

    fn tabs(count: u128) -> Items {
        let mut items = Items::default();
        for n in 1..=count {
            assert!(items.insert_tab(id(n), today()));
        }
        items
    }

    fn name_of(items: &Items, group: ItemId) -> String {
        match &items.get(group).unwrap().kind {
            ItemKind::Folder { name } => name.clone(),
            ItemKind::Tab(_) => panic!("not a group"),
        }
    }

    #[test]
    fn names_are_cleaned_bounded_and_never_blank() {
        assert_eq!(group_name("  Work \u{7} ").as_deref(), Some("Work"));
        assert_eq!(group_name("   "), None);
        assert_eq!(group_name("\u{202e}\u{0}"), None);
        assert_eq!(
            group_name(&"x".repeat(200)).map(|name| name.chars().count()),
            Some(MAX_GROUP_NAME_CHARS)
        );
    }

    #[test]
    fn a_group_takes_the_place_of_its_first_member_and_keeps_order() {
        let mut items = tabs(5);
        assert!(items.create_group(id(100), "Work", &[id(4), id(2)]));
        // Members keep sidebar order whatever order they were named in.
        assert_eq!(items.children(id(100)), &[id(2), id(4)]);
        assert_eq!(items.roots(today()), &[id(1), id(100), id(3), id(5)]);
        assert_eq!(items.get(id(2)).unwrap().parent, Some(id(100)));
        assert!(items.is_group(id(100)));
        assert_eq!(items.group_of(id(4)), Some(id(100)));
        assert_eq!(items.group_of(id(1)), None);
        assert_eq!(name_of(&items, id(100)), "Work");
        assert_eq!(
            items.today_order(today()),
            vec![id(1), id(2), id(4), id(3), id(5)]
        );
    }

    #[test]
    fn a_bad_request_changes_nothing() {
        let mut items = tabs(3);
        assert!(items.insert_tab(id(9), pinned()));
        let before = items.roots(today()).to_vec();
        for (name, members) in [
            ("", vec![id(1)]),
            ("G", vec![]),
            ("G", vec![id(1), id(1)]),
            ("G", vec![id(1), id(404)]),
            // A section other than the first member's.
            ("G", vec![id(1), id(9)]),
            ("G", vec![id(9)]),
        ] {
            assert!(!items.create_group(id(100), name, &members), "{members:?}");
            assert!(items.get(id(100)).is_none());
            assert_eq!(items.roots(today()), before);
        }
        // A folder is no member, and the new id may not already exist.
        assert!(items.create_group(id(100), "G", &[id(1)]));
        assert!(!items.create_group(id(101), "H", &[id(100)]));
        assert!(!items.create_group(id(100), "H", &[id(2)]));
    }

    #[test]
    fn grouping_tabs_out_of_a_group_dissolves_it_when_it_empties() {
        let mut items = tabs(4);
        assert!(items.create_group(id(100), "A", &[id(1), id(2)]));
        assert!(items.create_group(id(101), "B", &[id(1), id(2), id(3)]));
        // Both tabs of A moved into B: A is gone, B took A's place.
        assert!(items.get(id(100)).is_none());
        assert_eq!(items.roots(today()), &[id(101), id(4)]);
        assert_eq!(items.children(id(101)), &[id(1), id(2), id(3)]);
    }

    #[test]
    fn a_tab_moves_between_groups_and_out() {
        let mut items = tabs(5);
        assert!(items.create_group(id(100), "A", &[id(1), id(2)]));
        assert!(items.create_group(id(101), "B", &[id(4)]));
        assert!(items.move_tab_to_group(id(3), id(100), None));
        assert_eq!(items.children(id(100)), &[id(1), id(2), id(3)]);
        assert!(items.move_tab_to_group(id(5), id(100), Some(id(2))));
        assert_eq!(items.children(id(100)), &[id(1), id(5), id(2), id(3)]);
        // `before` must be in the group, and a tab cannot precede itself.
        assert!(!items.move_tab_to_group(id(4), id(100), Some(id(4))));
        assert!(!items.move_tab_to_group(id(4), id(100), Some(id(101))));
        // The last tab of B leaving dissolves B.
        assert!(items.move_tab_to_group(id(4), id(100), None));
        assert!(items.get(id(101)).is_none());
        assert!(!items.move_tab_to_group(id(4), id(404), None));
        assert!(!items.move_tab_to_group(id(404), id(100), None));
        assert!(!items.move_tab_to_group(id(100), id(100), None));
    }

    #[test]
    fn leaving_puts_the_tab_right_after_its_group() {
        let mut items = tabs(4);
        assert!(items.create_group(id(100), "A", &[id(1), id(2)]));
        assert_eq!(items.roots(today()), &[id(100), id(3), id(4)]);
        assert!(items.leave_group(id(2), None));
        assert_eq!(items.roots(today()), &[id(100), id(2), id(3), id(4)]);
        assert_eq!(items.group_of(id(2)), None);
        // Leaving with a target puts it before that item.
        assert!(items.create_group(id(101), "B", &[id(3), id(4)]));
        assert!(items.leave_group(id(4), Some(id(100))));
        assert_eq!(items.roots(today()), &[id(4), id(100), id(2), id(101)]);
        // The last member leaving dissolves the group.
        assert!(items.leave_group(id(1), None));
        assert!(items.get(id(100)).is_none());
        assert!(!items.leave_group(id(1), None));
    }

    #[test]
    fn ungroup_returns_the_tabs_in_the_groups_place() {
        let mut items = tabs(4);
        assert!(items.create_group(id(100), "A", &[id(2), id(3)]));
        assert_eq!(items.roots(today()), &[id(1), id(100), id(4)]);
        assert!(items.ungroup(id(100)));
        assert_eq!(items.roots(today()), &[id(1), id(2), id(3), id(4)]);
        assert!(items.get(id(100)).is_none());
        assert_eq!(items.get(id(2)).unwrap().parent, None);
        assert!(!items.ungroup(id(100)));
        assert!(!items.ungroup(id(1)));
    }

    #[test]
    fn rename_cleans_the_name_and_reports_a_change() {
        let mut items = tabs(2);
        assert!(items.create_group(id(100), "A", &[id(1)]));
        assert!(items.rename_group(id(100), "  Reading  "));
        assert_eq!(name_of(&items, id(100)), "Reading");
        assert!(!items.rename_group(id(100), "Reading"));
        assert!(!items.rename_group(id(100), "   "));
        assert!(!items.rename_group(id(2), "Nope"));
        assert_eq!(name_of(&items, id(100)), "Reading");
    }

    #[test]
    fn closing_the_last_tab_dissolves_the_group() {
        let mut items = tabs(3);
        assert!(items.create_group(id(100), "A", &[id(1), id(2)]));
        assert!(items.remove(id(1)).is_empty());
        assert!(items.is_group(id(100)));
        assert!(items.remove(id(2)).is_empty());
        assert!(items.get(id(100)).is_none());
        assert_eq!(items.roots(today()), &[id(3)]);
    }

    #[test]
    fn a_folder_in_the_pinned_section_is_not_a_group() {
        let mut items = Items::default();
        assert!(items.insert(Item {
            id: id(10),
            parent: None,
            placement: pinned(),
            kind: ItemKind::Folder { name: "P".into() },
        }));
        assert!(!items.is_group(id(10)));
        assert!(!items.ungroup(id(10)));
        assert!(!items.rename_group(id(10), "X"));
    }

    #[test]
    fn a_group_counts_against_the_item_limit() {
        let mut items = Items::default();
        for n in 1..=crate::session::MAX_SESSION_ITEMS as u128 {
            assert!(items.insert_tab(id(n), today()));
        }
        assert!(!items.create_group(id(9_999), "Full", &[id(1)]));
        assert!(items.get(id(9_999)).is_none());
        assert_eq!(items.group_of(id(1)), None);
    }

    #[test]
    fn a_group_survives_a_session_round_trip_as_a_plain_folder() {
        use crate::ids::ProfileId;
        use crate::profiles::{Profile, ProfileKind, Profiles};
        use crate::session::{restore, snapshot, PersistedKind};
        use crate::spaces::{Space, Spaces};

        let mut profiles = Profiles::default();
        profiles.insert(Profile {
            id: ProfileId::from(1),
            name: "Personal".into(),
            kind: ProfileKind::Default,
        });
        let mut spaces = Spaces::default();
        spaces.insert(Space {
            id: SpaceId::from(1),
            profile: ProfileId::from(1),
            name: "Space".into(),
            look: Default::default(),
        });
        // Tabs with an address, as a session keeps only pages it can reopen.
        let mut items = Items::default();
        for n in 1..=4 {
            let page = url::Url::parse(&format!("https://page{n}.example/")).unwrap();
            assert!(items.insert_unloaded_tab(id(n), today(), page, "Page"));
        }
        assert!(items.create_group(id(100), "Reading", &[id(2), id(3)]));

        let state = snapshot(
            &profiles,
            &spaces,
            &items,
            Some(SpaceId::from(1)),
            None,
            None,
        );
        // The stored form is the folder every build already reads: no field
        // an older build would refuse.
        let stored = state
            .items
            .iter()
            .find(|item| item.id == id(100))
            .expect("the group is saved");
        assert!(matches!(&stored.kind, PersistedKind::Folder { name } if name == "Reading"));
        let json = serde_json::to_value(&stored.kind).unwrap();
        assert_eq!(json, serde_json::json!({ "Folder": { "name": "Reading" } }));

        let restored = restore(state);
        assert!(restored.items.is_group(id(100)));
        assert_eq!(name_of(&restored.items, id(100)), "Reading");
        assert_eq!(restored.items.children(id(100)), &[id(2), id(3)]);
        assert_eq!(restored.items.roots(today()), &[id(1), id(100), id(4)]);
        assert_eq!(restored.items.group_of(id(3)), Some(id(100)));
    }
}
