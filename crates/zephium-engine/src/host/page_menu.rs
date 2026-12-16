//! Fork (T-985): the page items of a page's right-click menu and where they stand.

use std::collections::HashSet;

use zephium_core::commands::page_menu_group;
use zephium_core::ports::engine::PageMenuEntry;

const MAX_PAGE_MENU_ENTRIES: usize = 16;
const MAX_LABEL_CHARS: usize = 64;
const MAX_ACCELERATOR_BYTES: usize = 64;

pub(crate) fn admitted_entries(entries: Vec<PageMenuEntry>) -> Vec<PageMenuEntry> {
    let mut kept = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries {
        if kept.len() >= MAX_PAGE_MENU_ENTRIES {
            break;
        }
        if page_menu_group(&entry.command).is_none() {
            continue;
        }
        let label_chars = entry.label.chars().count();
        if label_chars == 0
            || label_chars > MAX_LABEL_CHARS
            || entry.label.chars().any(char::is_control)
        {
            continue;
        }
        if entry
            .accelerator
            .as_deref()
            .is_some_and(|acc| acc.len() > MAX_ACCELERATOR_BYTES)
        {
            continue;
        }
        if !seen.insert(entry.command.clone()) {
            continue;
        }
        kept.push(entry);
    }
    kept
}

impl super::EngineHost {
    pub(crate) fn set_page_menu(&mut self, entries: Vec<PageMenuEntry>) {
        *self.page_menu.borrow_mut() = admitted_entries(entries);
    }
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlannedRow {
    Native(usize),
    Custom(usize),
    Separator,
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub(crate) fn plan_page_menu(native: &[&str], entries: &[PageMenuEntry]) -> Vec<PlannedRow> {
    if entries.is_empty() {
        return (0..native.len()).map(PlannedRow::Native).collect();
    }

    let tail_start = native
        .iter()
        .position(|name| *name == "extension" || *name == "inspectElement")
        .unwrap_or(native.len());

    let mut raw = Vec::new();

    let has_native_forward = native.contains(&"forward");
    let custom_forward = if has_native_forward {
        None
    } else {
        entries.iter().position(|e| e.command == "nav.forward")
    };
    let back_index = native[..tail_start].iter().position(|name| *name == "back");

    if let (Some(fwd_idx), None) = (custom_forward, back_index) {
        raw.push(PlannedRow::Custom(fwd_idx));
    }
    for idx in 0..tail_start {
        raw.push(PlannedRow::Native(idx));
        if back_index == Some(idx) {
            if let Some(fwd_idx) = custom_forward {
                raw.push(PlannedRow::Custom(fwd_idx));
            }
        }
    }

    for group in [1usize, 2usize] {
        let mut pushed_sep = false;
        for (idx, entry) in entries.iter().enumerate() {
            if page_menu_group(&entry.command) == Some(group) {
                if !pushed_sep {
                    raw.push(PlannedRow::Separator);
                    pushed_sep = true;
                }
                raw.push(PlannedRow::Custom(idx));
            }
        }
    }

    raw.push(PlannedRow::Separator);
    for (idx, name) in native.iter().enumerate().skip(tail_start) {
        if *name != "inspectElement" {
            raw.push(PlannedRow::Native(idx));
        }
    }

    raw.push(PlannedRow::Separator);
    for (idx, entry) in entries.iter().enumerate() {
        if page_menu_group(&entry.command) == Some(3) {
            raw.push(PlannedRow::Custom(idx));
        }
    }
    for (idx, name) in native.iter().enumerate().skip(tail_start) {
        if *name == "inspectElement" {
            raw.push(PlannedRow::Native(idx));
        }
    }

    let mut out = Vec::with_capacity(raw.len());
    for row in raw {
        if row == PlannedRow::Separator
            && (out.is_empty() || out.last() == Some(&PlannedRow::Separator))
        {
            continue;
        }
        out.push(row);
    }
    while out.last() == Some(&PlannedRow::Separator) {
        out.pop();
    }
    out
}

/// Label of a Windows custom context-menu item, with `&` escaped so it stays
/// literal.
///
/// The accelerator is deliberately not shown. WebView2 custom items
/// (`ICoreWebView2Environment9::CreateContextMenuItem`) have no shortcut
/// column, and `ShortcutKeyDescription` is read-only, so a shortcut appended
/// after a tab is drawn as a tab glyph glued to the name (for example
/// `Save Page As...` followed by a tab and `Ctrl+S`). Only WebView2's own
/// items (Back, Refresh, Inspect) show a right-aligned shortcut.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub(crate) fn windows_label(label: &str, _accelerator: Option<&str>) -> String {
    label.replace('&', "&&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_core::commands::PAGE_MENU_GROUPS;

    fn entry(command: &str, label: &str) -> PageMenuEntry {
        PageMenuEntry {
            command: command.to_owned(),
            label: label.to_owned(),
            accelerator: None,
        }
    }

    fn all_page_menu_entries() -> Vec<PageMenuEntry> {
        PAGE_MENU_GROUPS
            .iter()
            .flat_map(|group| group.iter())
            .map(|id| entry(id, id))
            .collect()
    }

    #[test]
    fn page_menu_plan_places_all_groups_around_native_items() {
        let native = ["back", "reload", "extension", "inspectElement"];
        let entries = all_page_menu_entries();
        assert_eq!(entries.len(), 8);
        assert_eq!(
            plan_page_menu(&native, &entries),
            vec![
                PlannedRow::Native(0),
                PlannedRow::Custom(0),
                PlannedRow::Native(1),
                PlannedRow::Separator,
                PlannedRow::Custom(1),
                PlannedRow::Custom(2),
                PlannedRow::Separator,
                PlannedRow::Custom(3),
                PlannedRow::Custom(4),
                PlannedRow::Custom(5),
                PlannedRow::Custom(6),
                PlannedRow::Separator,
                PlannedRow::Native(2),
                PlannedRow::Separator,
                PlannedRow::Custom(7),
                PlannedRow::Native(3),
            ]
        );
    }

    #[test]
    fn page_menu_plan_skips_custom_forward_when_native_has_forward() {
        let native = ["back", "forward", "reload", "inspectElement"];
        let entries = all_page_menu_entries();
        let planned = plan_page_menu(&native, &entries);
        assert!(!planned.contains(&PlannedRow::Custom(0)));
        assert_eq!(
            &planned[..3],
            &[
                PlannedRow::Native(0),
                PlannedRow::Native(1),
                PlannedRow::Native(2),
            ]
        );
    }

    #[test]
    fn page_menu_plan_empty_entries_leaves_native_unchanged() {
        let native = ["back", "reload", "extension", "inspectElement"];
        assert_eq!(
            plan_page_menu(&native, &[]),
            vec![
                PlannedRow::Native(0),
                PlannedRow::Native(1),
                PlannedRow::Native(2),
                PlannedRow::Native(3),
            ]
        );
    }

    #[test]
    fn page_menu_plan_empty_native_starts_with_custom_row() {
        let entries = all_page_menu_entries();
        let planned = plan_page_menu(&[], &entries);
        assert!(matches!(planned.first(), Some(PlannedRow::Custom(_))));
        assert_ne!(planned.first(), Some(&PlannedRow::Separator));
    }

    #[test]
    fn page_menu_plan_never_has_leading_trailing_or_adjacent_separators() {
        let all = all_page_menu_entries();
        let cases: [(&[&str], &[PageMenuEntry]); 5] = [
            (&["back", "reload", "extension", "inspectElement"], &all),
            (&["inspectElement"], &all[1..3]),
            (&["extension"], &all[7..8]),
            (&[], &all[3..7]),
            (&["back", "forward"], &all[0..1]),
        ];
        for (native, entries) in cases {
            let planned = plan_page_menu(native, entries);
            assert_ne!(planned.first(), Some(&PlannedRow::Separator));
            assert_ne!(planned.last(), Some(&PlannedRow::Separator));
            for pair in planned.windows(2) {
                assert!(
                    !(pair[0] == PlannedRow::Separator && pair[1] == PlannedRow::Separator),
                    "adjacent separators in {planned:?}"
                );
            }
        }
    }

    #[test]
    fn page_menu_windows_label_escapes_ampersand_and_omits_shortcut() {
        assert_eq!(windows_label("Save & Go", Some("Ctrl+S")), "Save && Go");
        assert_eq!(windows_label("Print", Some("nonsense")), "Print");
        assert_eq!(windows_label("Print", None), "Print");
        for (label, accelerator) in [
            ("Save Page As...", Some("CmdOrCtrl+S")),
            ("Screenshot", Some("CmdOrCtrl+Shift+X")),
            ("Save & Go", Some("Ctrl+S")),
        ] {
            assert!(
                !windows_label(label, accelerator).contains('\t'),
                "label must not carry a shortcut tab: {label}"
            );
        }
    }

    #[test]
    fn page_menu_admitted_entries_filters_invalid_duplicates_and_caps_count() {
        let mut raw = vec![
            entry("page.devtools", "Inspect"),
            entry("page.save", ""),
            entry("page.save", "Save\nAs"),
            entry("page.save", "Save Page As"),
            entry("page.save", "Save Page As Duplicate"),
            entry("page.print", "Print"),
        ];
        for i in 0..20 {
            raw.push(entry("page.qr", &format!("QR {i}")));
        }
        let kept = admitted_entries(raw);
        assert!(kept.len() <= MAX_PAGE_MENU_ENTRIES);
        let ids: Vec<&str> = kept.iter().map(|e| e.command.as_str()).collect();
        assert_eq!(ids, vec!["page.save", "page.print", "page.qr"]);
        assert_eq!(kept[0].label, "Save Page As");
    }
}
