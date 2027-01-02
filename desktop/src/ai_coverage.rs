//! Fork: what the AI gets, action by action (T-1280).
//!
//! The table is the approved list of `docs/fork-ai-coverage.md`, row by row. The
//! tests fail when the table and the document differ in a section, a bullet point
//! or a count. The last tests tie the tool names of the table to the code: every
//! tool the code declares is named by a row or listed in `EXTRA` with a reason,
//! and every name a row gives is a tool the code declares.

use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sorted {
    Needed,
    Rare,
    CommandOnly,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    /// The tools that do the action today: Ask Zephium names or outside names.
    Tool(&'static [&'static str]),
    /// The todo task that will add the action.
    Open(&'static str),
    /// Nothing: a command only, or blocked for the AI.
    Nothing,
}

impl By {
    /// The tool names a row names: none for a task or for nothing.
    fn names(self) -> &'static [&'static str] {
        match self {
            By::Tool(names) => names,
            By::Open(_) | By::Nothing => &[],
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Row {
    part: &'static str,
    action: &'static str,
    sorted: Sorted,
    by: By,
}

const ROWS: &[Row] = &[
    // Mail: AI needs it
    Row {
        part: "Mail",
        action: "List accounts and folders",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_accounts", "mail_folders"]),
    },
    Row {
        part: "Mail",
        action: "Search and filter mail",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_search", "mail_list", "mail_search_server"]),
    },
    Row {
        part: "Mail",
        action: "Read a mail or a whole conversation",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_read", "mail_conversation", "mail_open_now"]),
    },
    Row {
        part: "Mail",
        action: "Read attachments",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_attachments", "mail_attachment_read"]),
    },
    Row {
        part: "Mail",
        action: "Mark read / unread",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_mark_read"]),
    },
    Row {
        part: "Mail",
        action: "Star / unstar",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_flag"]),
    },
    Row {
        part: "Mail",
        action: "Move to folder",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_move"]),
    },
    Row {
        part: "Mail",
        action: "Copy to folder",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_copy"]),
    },
    Row {
        part: "Mail",
        action: "Add / remove label",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_label", "mail_unlabel"]),
    },
    Row {
        part: "Mail",
        action: "Archive",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_archive"]),
    },
    Row {
        part: "Mail",
        action: "Mark as junk",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_junk", "mail_not_junk"]),
    },
    Row {
        part: "Mail",
        action: "Move to Trash",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_trash", "mail_restore"]),
    },
    Row {
        part: "Mail",
        action: "Snooze",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_snooze", "mail_unsnooze", "mail_snoozed"]),
    },
    Row {
        part: "Mail",
        action: "Create / rename folder",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_folder_create", "mail_folder_rename"]),
    },
    Row {
        part: "Mail",
        action: "Write a draft",
        sorted: Sorted::Needed,
        by: By::Tool(&[
            "mail_draft",
            "mail_compose",
            "mail_drafts",
            "mail_draft_read",
            "mail_draft_change",
            "mail_draft_delete",
        ]),
    },
    Row {
        part: "Mail",
        action: "Reply / reply all / forward",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_reply", "mail_forward"]),
    },
    Row {
        part: "Mail",
        action: "Send (asks first)",
        sorted: Sorted::Needed,
        by: By::Tool(&["mail_send"]),
    },
    Row {
        part: "Mail",
        action: "Send later",
        sorted: Sorted::Needed,
        by: By::Tool(&[
            "mail_send_later",
            "mail_scheduled",
            "mail_reschedule",
            "mail_cancel_scheduled",
        ]),
    },
    Row {
        part: "Mail",
        action: "Undo",
        sorted: Sorted::Needed,
        by: By::Open("T-1346"),
    },
    // Mail: useful, but rare
    Row {
        part: "Mail",
        action: "Save attachments",
        sorted: Sorted::Rare,
        by: By::Tool(&["mail_attachment_save"]),
    },
    Row {
        part: "Mail",
        action: "Attach files",
        sorted: Sorted::Rare,
        by: By::Tool(&["mail_attach"]),
    },
    Row {
        part: "Mail",
        action: "Mark whole folder as read",
        sorted: Sorted::Rare,
        by: By::Tool(&["mail_folder_mark_read"]),
    },
    Row {
        part: "Mail",
        action: "Contacts",
        sorted: Sorted::Rare,
        by: By::Tool(&["mail_contacts", "mail_contact_save", "mail_contact_remove"]),
    },
    Row {
        part: "Mail",
        action: "Filter rules",
        sorted: Sorted::Rare,
        by: By::Tool(&[
            "mail_rules",
            "mail_rule_add",
            "mail_rule_change",
            "mail_rule_delete",
        ]),
    },
    Row {
        part: "Mail",
        action: "Saved searches",
        sorted: Sorted::Rare,
        by: By::Tool(&[
            "mail_saved_searches",
            "mail_saved_searches_add",
            "mail_saved_searches_remove",
        ]),
    },
    Row {
        part: "Mail",
        action: "Delete for good (always asks)",
        sorted: Sorted::Rare,
        by: By::Tool(&["mail_delete"]),
    },
    Row {
        part: "Mail",
        action: "Delete a folder (always asks)",
        sorted: Sorted::Rare,
        by: By::Tool(&["mail_folder_delete"]),
    },
    Row {
        part: "Mail",
        action: "Check for new mail",
        sorted: Sorted::Rare,
        by: By::Tool(&["mail_check_new"]),
    },
    // Mail: command only
    Row {
        part: "Mail",
        action: "Text formatting buttons",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Mail",
        action: "Fold and expand folders",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Mail",
        action: "Load images",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Mail",
        action: "Print, open in new window",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Mail",
        action: "Account order and colours",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Mail",
        action: "Signatures",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Mail",
        action: "Settings of the mail view",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    // Mail: never for the AI
    Row {
        part: "Mail",
        action: "Add or remove an account",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Mail",
        action: "Passwords and sign-in",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Mail",
        action: "Encryption keys",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Mail",
        action: "Empty a whole mailbox",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    // Calendar: AI needs it
    Row {
        part: "Calendar",
        action: "List calendars",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_calendars"]),
    },
    Row {
        part: "Calendar",
        action: "Show and search events",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_list", "calendar_search", "calendar_event"]),
    },
    Row {
        part: "Calendar",
        action: "Find free time",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_free_slots"]),
    },
    Row {
        part: "Calendar",
        action: "Create event",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_create"]),
    },
    Row {
        part: "Calendar",
        action: "Change event",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_update"]),
    },
    Row {
        part: "Calendar",
        action: "Repeating events (one or all)",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_create", "calendar_update", "calendar_delete"]),
    },
    Row {
        part: "Calendar",
        action: "Move / copy to another calendar",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_move", "calendar_copy"]),
    },
    Row {
        part: "Calendar",
        action: "Duplicate",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_copy"]),
    },
    Row {
        part: "Calendar",
        action: "Reminders",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_update"]),
    },
    Row {
        part: "Calendar",
        action: "Invite guests (asks first)",
        sorted: Sorted::Needed,
        by: By::Tool(&[
            "calendar_invite",
            "calendar_change_meeting",
            "calendar_cancel_meeting",
        ]),
    },
    Row {
        part: "Calendar",
        action: "Answer invitations (asks first)",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_respond", "mail_invitation"]),
    },
    Row {
        part: "Calendar",
        action: "Delete event (always asks)",
        sorted: Sorted::Needed,
        by: By::Tool(&["calendar_delete"]),
    },
    // Calendar: useful, but rare
    Row {
        part: "Calendar",
        action: "Add Google Meet or meeting room",
        sorted: Sorted::Rare,
        by: By::Tool(&["calendar_invite"]),
    },
    Row {
        part: "Calendar",
        action: "Create task from event",
        sorted: Sorted::Rare,
        by: By::Open("T-1293"),
    },
    Row {
        part: "Calendar",
        action: "Import / export .ics",
        sorted: Sorted::Rare,
        by: By::Tool(&["calendar_import", "calendar_export"]),
    },
    Row {
        part: "Calendar",
        action: "Show or hide calendars",
        sorted: Sorted::Rare,
        by: By::Tool(&["calendar_show"]),
    },
    Row {
        part: "Calendar",
        action: "Sync now",
        sorted: Sorted::Rare,
        by: By::Tool(&["calendar_sync"]),
    },
    // Calendar: command only
    Row {
        part: "Calendar",
        action: "Day, week, month, year view",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Calendar",
        action: "Previous, next, today",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Calendar",
        action: "Calendar colours and names",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Calendar",
        action: "Fold account list",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    // Calendar: never for the AI
    Row {
        part: "Calendar",
        action: "Add or remove an account",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Calendar",
        action: "Passwords and sign-in",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    // Browser: AI needs it
    Row {
        part: "Browser",
        action: "List tabs",
        sorted: Sorted::Needed,
        by: By::Tool(&["list_all_tabs", "tabs_list"]),
    },
    Row {
        part: "Browser",
        action: "Open, show, close tabs",
        sorted: Sorted::Needed,
        by: By::Tool(&["browse_open", "focus_tab", "close_tab"]),
    },
    Row {
        part: "Browser",
        action: "Read a page",
        sorted: Sorted::Needed,
        by: By::Tool(&["page_read", "browse_read"]),
    },
    Row {
        part: "Browser",
        action: "Click, type, choose, scroll on a page",
        sorted: Sorted::Needed,
        by: By::Tool(&[
            "browse_click",
            "browse_type",
            "browse_select",
            "browse_scroll",
        ]),
    },
    Row {
        part: "Browser",
        action: "Go to a page, back, reload",
        sorted: Sorted::Needed,
        by: By::Tool(&["browse_open", "tab_back", "tab_forward", "tab_reload"]),
    },
    Row {
        part: "Browser",
        action: "Tab groups: create, name, add, remove",
        sorted: Sorted::Needed,
        by: By::Tool(&[
            "tab_group_create",
            "tab_group_rename",
            "tab_group_move",
            "tab_group_end",
            "tab_group_close",
        ]),
    },
    Row {
        part: "Browser",
        action: "Move tabs to a Space",
        sorted: Sorted::Needed,
        by: By::Tool(&["tab_to_space"]),
    },
    Row {
        part: "Browser",
        action: "Pin, add to Essentials",
        sorted: Sorted::Needed,
        by: By::Tool(&["tab_essential"]),
    },
    Row {
        part: "Browser",
        action: "Search bookmarks and history",
        sorted: Sorted::Needed,
        by: By::Tool(&["bookmarks_search", "history_search"]),
    },
    Row {
        part: "Browser",
        action: "Add bookmark",
        sorted: Sorted::Needed,
        by: By::Tool(&["bookmark_add"]),
    },
    Row {
        part: "Browser",
        action: "Reopen closed tab",
        sorted: Sorted::Needed,
        by: By::Tool(&["tabs_closed", "tab_reopen"]),
    },
    // Browser: useful, but rare
    Row {
        part: "Browser",
        action: "Bookmark folders",
        sorted: Sorted::Rare,
        by: By::Tool(&[
            "bookmarks_list",
            "bookmark_folder_create",
            "bookmark_rename",
            "bookmark_move",
            "bookmark_folder_delete",
        ]),
    },
    Row {
        part: "Browser",
        action: "Reading list",
        sorted: Sorted::Rare,
        by: By::Tool(&[
            "reading_list",
            "reading_list_add",
            "reading_list_read",
            "reading_list_remove",
        ]),
    },
    Row {
        part: "Browser",
        action: "Downloads: pause, resume, open folder",
        sorted: Sorted::Rare,
        by: By::Tool(&[
            "download_pause",
            "download_resume",
            "download_cancel",
            "download_show",
        ]),
    },
    Row {
        part: "Browser",
        action: "Create / rename Space",
        sorted: Sorted::Rare,
        by: By::Tool(&[
            "spaces_list",
            "space_create",
            "space_rename",
            "space_switch",
            "space_delete",
        ]),
    },
    Row {
        part: "Browser",
        action: "Duplicate, mute, put to sleep",
        sorted: Sorted::Rare,
        by: By::Tool(&["tab_duplicate", "tab_mute", "tab_sleep"]),
    },
    Row {
        part: "Browser",
        action: "Split view",
        sorted: Sorted::Rare,
        by: By::Tool(&["tab_split", "tab_unsplit"]),
    },
    Row {
        part: "Browser",
        action: "Screenshot",
        sorted: Sorted::Rare,
        by: By::Tool(&["page_screenshot"]),
    },
    Row {
        part: "Browser",
        action: "Reader text, translate",
        sorted: Sorted::Rare,
        by: By::Tool(&["page_reader", "page_translate"]),
    },
    Row {
        part: "Browser",
        action: "Upload a file, date pickers, drag",
        sorted: Sorted::Rare,
        by: By::Tool(&["browse_click", "browse_type", "browse_select"]),
    },
    // Browser: command only
    Row {
        part: "Browser",
        action: "Zoom, find on page",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Sidebar and toolbar buttons",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "PDF viewer buttons",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Media player buttons",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Reader look",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Mini and private windows (open)",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "QR code, copy link",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Screenshot drawing tools",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    // Browser: never for the AI
    Row {
        part: "Browser",
        action: "Passwords and passkeys",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Site permissions",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Install or remove extensions",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Ad blocker and security warnings",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Clear browsing data",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Browser",
        action: "Anything in a private window",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    // Notes, tasks and the rest: AI needs it
    Row {
        part: "Notes, tasks and the rest",
        action: "Notes: search, read, create, edit",
        sorted: Sorted::Needed,
        by: By::Tool(&["notes_search", "note_read", "note_create", "note_edit"]),
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Tasks: list, create, edit, complete",
        sorted: Sorted::Needed,
        by: By::Tool(&["tasks_list", "task_create", "task_edit", "task_complete"]),
    },
    // Notes, tasks and the rest: useful, but rare
    Row {
        part: "Notes, tasks and the rest",
        action: "Delete note or task (with undo)",
        sorted: Sorted::Rare,
        by: By::Tool(&["note_delete", "task_delete"]),
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Task lists and priorities",
        sorted: Sorted::Rare,
        by: By::Open("T-1293"),
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Focus timer",
        sorted: Sorted::Rare,
        by: By::Tool(&["focus_timer"]),
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Theme and text size",
        sorted: Sorted::Rare,
        by: By::Tool(&["settings_change", "settings_read"]),
    },
    // Notes, tasks and the rest: command only
    Row {
        part: "Notes, tasks and the rest",
        action: "All other settings",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Onboarding",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Ask Zephium's own buttons",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Updates",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Profile look",
        sorted: Sorted::CommandOnly,
        by: By::Nothing,
    },
    // Notes, tasks and the rest: never for the AI
    Row {
        part: "Notes, tasks and the rest",
        action: "The AI's own rights",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Accounts",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Security and privacy settings",
        sorted: Sorted::Never,
        by: By::Nothing,
    },
];

/// The document, as its sections and its bullet points.
const DOC: &str = include_str!("../../docs/fork-ai-coverage.md");

/// A bullet point with its section and its group.
type Item = (String, Sorted, String);

/// Reads the four sections and their bullet points, stopping before the scan list.
fn document() -> (Vec<(String, Sorted)>, Vec<Item>) {
    let mut sections = Vec::new();
    let mut items = Vec::new();
    let mut part: Option<String> = None;
    let mut sorted: Option<Sorted> = None;
    for line in DOC.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            if heading == "Everything the scan found" {
                break;
            }
            part = Some(heading.to_string());
            sorted = None;
        } else if let Some(heading) = line.strip_prefix("### ") {
            let current = part
                .clone()
                .unwrap_or_else(|| panic!("group `{heading}` has no section"));
            let prefix = format!("{current}: ");
            let label = heading
                .strip_prefix(prefix.as_str())
                .unwrap_or_else(|| panic!("group `{heading}` is not under `{current}`"));
            let group = match label {
                "AI needs it" => Sorted::Needed,
                "useful, but rare" => Sorted::Rare,
                "command only" => Sorted::CommandOnly,
                "never for the AI" => Sorted::Never,
                other => panic!("unknown group `{other}`"),
            };
            sorted = Some(group);
            sections.push((current, group));
        } else if let Some(action) = line.strip_prefix("- ") {
            let current = part
                .clone()
                .unwrap_or_else(|| panic!("bullet `{action}` has no section"));
            let group = sorted.unwrap_or_else(|| panic!("bullet `{action}` has no group"));
            items.push((current, group, action.to_string()));
        }
    }
    (sections, items)
}

fn table_items() -> Vec<Item> {
    ROWS.iter()
        .map(|row| (row.part.to_string(), row.sorted, row.action.to_string()))
        .collect()
}

fn table_sections() -> Vec<(String, Sorted)> {
    let mut sections: Vec<(String, Sorted)> = Vec::new();
    for row in ROWS {
        let section = (row.part.to_string(), row.sorted);
        if sections.last() != Some(&section) {
            sections.push(section);
        }
    }
    sections
}

fn is_task_id(text: &str) -> bool {
    text.strip_prefix("T-")
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

#[test]
fn table_and_document_list_the_same_sections_and_bullet_points() {
    let (sections, items) = document();
    assert_eq!(
        table_sections(),
        sections,
        "the sections or their groups differ between the document and the table"
    );
    let table = table_items();
    let missing: Vec<&Item> = items.iter().filter(|item| !table.contains(item)).collect();
    let extra: Vec<&Item> = table.iter().filter(|item| !items.contains(item)).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "bullet points without a row: {missing:?}; rows without a bullet point: {extra:?}"
    );
    assert_eq!(table, items, "the same bullet points are in another order");
}

#[test]
fn counts_are_44_27_24_and_15() {
    let count = |sorted: Sorted| ROWS.iter().filter(|row| row.sorted == sorted).count();
    assert_eq!(count(Sorted::Needed), 44, "AI needs it");
    assert_eq!(count(Sorted::Rare), 27, "useful, but rare");
    assert_eq!(count(Sorted::CommandOnly), 24, "command only");
    assert_eq!(count(Sorted::Never), 15, "never for the AI");
    assert_eq!(ROWS.len(), 110);
    for (label, expected) in [
        ("AI needs it", 44),
        ("Useful, but rare", 27),
        ("Command only", 24),
        ("Never for the AI", 15),
    ] {
        assert!(
            DOC.contains(&format!("| {label} | {expected} |")),
            "the document summary lacks `{label}` with {expected}"
        );
    }
}

#[test]
fn only_needed_and_rare_actions_name_a_tool_or_a_task() {
    for row in ROWS {
        match (row.sorted, row.by) {
            (Sorted::Needed | Sorted::Rare, By::Tool(names)) => {
                assert!(
                    !names.is_empty() && names.iter().all(|name| !name.is_empty()),
                    "{}: {} names no tool",
                    row.part,
                    row.action
                );
            }
            (Sorted::Needed | Sorted::Rare, By::Open(task)) => {
                assert!(
                    is_task_id(task),
                    "{}: {} names `{task}`, not a task",
                    row.part,
                    row.action
                );
            }
            (Sorted::CommandOnly | Sorted::Never, By::Nothing) => {}
            _ => panic!(
                "{}: {} is {:?} but has {:?}",
                row.part, row.action, row.sorted, row.by
            ),
        }
    }
}

/// The Ask adapter files that `contract_tests` runs, and the outside list. Their
/// specs are private to their modules, so the names are read as source, the way
/// `catalog.rs` reads its adapters: `const X: &str = "name";` lines and the
/// `name: "name",` rows of the outside list.
const SOURCES: &[&str] = &[
    include_str!("assist_tools/app_views.rs"),
    include_str!("assist_tools/browser.rs"),
    include_str!("assist_tools/calendar_files.rs"),
    include_str!("assist_tools/calendar_guests.rs"),
    include_str!("assist_tools/calendar_more.rs"),
    include_str!("assist_tools/calendar_read.rs"),
    include_str!("assist_tools/calendar_write.rs"),
    include_str!("assist_tools/data.rs"),
    include_str!("assist_tools/downloads.rs"),
    include_str!("assist_tools/mail_drafts.rs"),
    include_str!("assist_tools/mail_files.rs"),
    include_str!("assist_tools/mail_folders.rs"),
    include_str!("assist_tools/mail_later.rs"),
    include_str!("assist_tools/mail_more.rs"),
    include_str!("assist_tools/mail_org.rs"),
    include_str!("assist_tools/mail_people.rs"),
    include_str!("assist_tools/mail_read.rs"),
    include_str!("assist_tools/mail_rules.rs"),
    include_str!("assist_tools/mail_send.rs"),
    include_str!("assist_tools/notes.rs"),
    include_str!("assist_tools/page_tools.rs"),
    include_str!("assist_tools/pdf.rs"),
    include_str!("assist_tools/sandbox.rs"),
    include_str!("assist_tools/saved.rs"),
    include_str!("assist_tools/settings.rs"),
    include_str!("assist_tools/spaces.rs"),
    include_str!("assist_tools/tabs.rs"),
    include_str!("assist_tools/tasks.rs"),
    include_str!("mcp_server/catalog.rs"),
];

/// Tools no row names, each with the reason it has no row.
const EXTRA: &[(&str, &str)] = &[
    (
        "app_open",
        "opens a view of the app; the view rows are commands without an AI tool",
    ),
    (
        "calendar_holidays",
        "looks up public holidays; no approved row covers holidays",
    ),
    (
        "run_sandbox_script",
        "runs a Python script in the sandbox; no approved row covers scripts",
    ),
    (
        "pdf_list_open",
        "lists the PDFs open in the viewer; no approved row covers reading PDFs",
    ),
    (
        "pdf_read",
        "reads an open PDF; no approved row covers reading PDFs",
    ),
    (
        "downloads_list",
        "lists downloads; the Downloads row is about pausing, resuming and opening the folder (T-1288)",
    ),
    (
        "bookmark_remove",
        "removes a bookmark; the Add bookmark row covers only adding",
    ),
];

/// Words no tool name may contain: a tool with one is blocked for the AI, as a
/// Never row says.
const NEVER_WORDS: &[&str] = &[
    "account_add",
    "account_remove",
    "password",
    "passkey",
    "permission",
    "extension",
    "clear_",
    "empty_",
];

/// The text between the quotes at the start of `text`.
fn quoted(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('"')?;
    rest.find('"').map(|end| &rest[..end])
}

/// Whether `name` has the shape of a tool name: 3 to 40 of a to z and underscore.
fn well_formed(name: &str) -> bool {
    (3..=40).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
}

/// Every tool name the sources declare, sorted, without repeats.
fn tool_names() -> BTreeSet<&'static str> {
    let mut names = BTreeSet::new();
    for source in SOURCES.iter().copied() {
        // The tests come last in each file; their constants are not tools.
        let code = source.split("#[cfg(test)]").next().unwrap_or(source);
        for line in code.lines().map(str::trim) {
            let declared = match line.strip_prefix("const ") {
                Some(rest) => rest
                    .split_once(": &str = ")
                    .and_then(|(_, literal)| quoted(literal)),
                None => line.strip_prefix("name: ").and_then(quoted),
            };
            if let Some(name) = declared.filter(|name| well_formed(name)) {
                names.insert(name);
            }
        }
    }
    names
}

/// The tool names the rows name, sorted, without repeats.
fn named_by_rows() -> BTreeSet<&'static str> {
    ROWS.iter()
        .flat_map(|row| row.by.names().iter().copied())
        .collect()
}

#[test]
fn the_sources_declare_the_tools_the_table_is_about() {
    let tools = tool_names();
    for tool in ["browse_click", "mail_send", "run_sandbox_script"] {
        assert!(
            tools.contains(tool),
            "the sources declare no {tool}: the scan found too few tools"
        );
    }
}

#[test]
fn every_tool_is_named_by_a_row_or_listed_in_extra() {
    let named = named_by_rows();
    for tool in tool_names() {
        assert!(
            named.contains(tool) || EXTRA.iter().any(|(extra, _)| *extra == tool),
            "tool {tool} is named by no row and is not in EXTRA"
        );
    }
}

#[test]
fn every_tool_a_row_names_exists() {
    let tools = tool_names();
    for row in ROWS {
        for tool in row.by.names() {
            assert!(
                tools.contains(tool),
                "{}: {} names tool {tool}, which no source declares",
                row.part,
                row.action
            );
        }
    }
}

#[test]
fn extra_lists_only_real_tools_that_no_row_names() {
    let tools = tool_names();
    let named = named_by_rows();
    for (tool, reason) in EXTRA {
        assert!(
            tools.contains(tool),
            "EXTRA names tool {tool}, which no source declares"
        );
        assert!(
            !named.contains(tool),
            "EXTRA names tool {tool}, which a row already names"
        );
        assert!(!reason.is_empty(), "EXTRA gives no reason for tool {tool}");
    }
}

#[test]
fn no_tool_has_a_word_a_never_row_blocks() {
    for tool in tool_names() {
        for word in NEVER_WORDS {
            assert!(
                !tool.contains(*word),
                "tool {tool} contains `{word}`, which a Never row blocks for the AI"
            );
        }
    }
}

/// Every command of the generated bindings, sorted (T-1328).
const COMMANDS: &str = include_str!("ai_coverage_commands.txt");

/// The TypeScript bindings generated from the Rust commands.
const BINDINGS: &str = include_str!("../../frame/src/shared/ipc/bindings.ts");

/// The command names the bindings invoke. A call may span lines, so this reads
/// the first quoted argument after each call.
fn bound_commands() -> BTreeSet<&'static str> {
    let (_, rest) = BINDINGS
        .split_once("export const commands = {")
        .expect("the bindings have no commands");
    // A checkout may use CRLF, so the end is found without the line ending.
    let block = rest.split("\n};").next().unwrap_or(rest);
    block
        .split("__TAURI_INVOKE")
        .skip(1)
        .filter_map(|call| {
            let (_, name) = call.split_once("(\"")?;
            name.split_once('"').map(|(name, _)| name)
        })
        .collect()
}

/// The lines of the command list, without comments and blank lines.
fn command_list() -> impl Iterator<Item = Vec<&'static str>> {
    COMMANDS
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split(" | ").collect())
}

/// The `Part: Action` names of the rows.
fn row_keys() -> BTreeSet<String> {
    ROWS.iter()
        .map(|row| format!("{}: {}", row.part, row.action))
        .collect()
}

#[test]
fn every_command_is_sorted_and_every_sorted_command_exists() {
    let bound = bound_commands();
    assert!(bound.contains("mail_send") && bound.contains("about_info"));
    let mut listed = BTreeSet::new();
    for fields in command_list() {
        if let [command, _] = fields[..] {
            assert!(listed.insert(command), "{command} is listed twice");
        }
    }
    let unsorted: Vec<_> = bound.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(&bound).collect();
    assert!(
        unsorted.is_empty() && gone.is_empty(),
        "commands without a line: {unsorted:?}; lines without a command: {gone:?}"
    );
}

#[test]
fn every_command_has_an_action_or_a_reason_and_every_action_is_covered() {
    let keys = row_keys();
    let commands = bound_commands();
    let mut named = BTreeSet::new();
    let mut elsewhere = BTreeSet::new();
    for fields in command_list() {
        match fields[..] {
            [command, target] => match target.strip_prefix("internal: ") {
                Some(reason) => assert_eq!(
                    reason.split_whitespace().count(),
                    3,
                    "{command}: the reason `{reason}` is not three words"
                ),
                None => {
                    assert!(keys.contains(target), "{command}: no action `{target}`");
                    named.insert(target.to_string());
                }
            },
            [kind, action, by] => {
                assert!(keys.contains(action), "no action `{action}`");
                match kind {
                    "shared command" => {
                        assert!(commands.contains(by), "{action}: no command `{by}`");
                    }
                    "no command" => assert!(is_task_id(by), "{action}: `{by}` is no task"),
                    other => panic!("{action}: unknown kind `{other}`"),
                }
                assert!(
                    elsewhere.insert(action.to_string()),
                    "{action} is listed twice"
                );
            }
            _ => panic!("malformed line: {fields:?}"),
        }
    }
    let both: Vec<_> = named.intersection(&elsewhere).collect();
    assert!(both.is_empty(), "actions listed twice over: {both:?}");
    let uncovered: Vec<_> = keys
        .iter()
        .filter(|key| !named.contains(*key) && !elsewhere.contains(*key))
        .collect();
    assert!(uncovered.is_empty(), "actions not covered: {uncovered:?}");
}
