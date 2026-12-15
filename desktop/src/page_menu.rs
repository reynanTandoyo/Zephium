//! Fork (T-985): the page items of a page's right-click menu, in the interface
//! language with the person's shortcuts.

use zephium_core::commands::{ResolvedCommand, PAGE_MENU_GROUPS};
use zephium_core::ports::engine::PageMenuEntry;

pub(crate) fn entries(
    resolved: &[ResolvedCommand],
    offers: impl Fn(&str) -> bool,
) -> Vec<PageMenuEntry> {
    let mut items = Vec::new();
    for group in PAGE_MENU_GROUPS {
        for &id in *group {
            if !offers(id) {
                continue;
            }
            let Some(command) = resolved.iter().find(|command| command.id == id) else {
                continue;
            };
            items.push(PageMenuEntry {
                command: id.to_owned(),
                label: crate::menu_text::label(command.title),
                accelerator: command.accelerator.clone(),
            });
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use zephium_core::commands;

    #[test]
    fn page_menu_entries_follow_group_order_with_labels_and_accelerators() {
        let resolved = commands::resolve(&HashMap::new());
        let items = entries(&resolved, |_| true);
        let expected_ids: Vec<&str> = PAGE_MENU_GROUPS
            .iter()
            .flat_map(|group| group.iter().copied())
            .collect();
        assert_eq!(items.len(), 8);
        let actual_ids: Vec<&str> = items.iter().map(|entry| entry.command.as_str()).collect();
        assert_eq!(actual_ids, expected_ids);

        let entry = |id: &str| {
            items
                .iter()
                .find(|entry| entry.command == id)
                .unwrap_or_else(|| panic!("missing page menu entry {id}"))
        };
        assert_eq!(entry("page.save").label, "Save Page As…");
        assert_eq!(entry("page.print").label, "Print…");
        assert_eq!(entry("page.viewSource").label, "View Page Source");
        assert!(entry("page.save").accelerator.is_some());
        assert!(entry("page.print").accelerator.is_some());
        assert!(entry("page.viewSource").accelerator.is_some());
    }

    #[test]
    fn page_menu_entries_skip_unoffered_commands() {
        let resolved = commands::resolve(&HashMap::new());
        let items = entries(&resolved, |id| id != "page.reader");
        assert_eq!(items.len(), 7);
        assert!(!items.iter().any(|entry| entry.command == "page.reader"));
    }

    #[test]
    fn page_menu_entries_reflect_unbound_override() {
        let overrides = HashMap::from([("page.print".to_owned(), String::new())]);
        let resolved = commands::resolve(&overrides);
        let items = entries(&resolved, |_| true);
        let print = items
            .iter()
            .find(|entry| entry.command == "page.print")
            .expect("page.print entry");
        assert_eq!(print.accelerator, None);
    }
}
