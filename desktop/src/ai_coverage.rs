//! Fork: what the AI gets, action by action (T-1280).
//!
//! The table is the approved list of `docs/fork-ai-coverage.md`, row by row. The
//! tests fail when the table and the document differ in a section, a bullet point
//! or a count.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sorted {
    Needed,
    Rare,
    CommandOnly,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    /// The inner tool that does the action today.
    Tool(&'static str),
    /// The todo task that will add the action.
    Open(&'static str),
    /// Nothing: a command only, or blocked for the AI.
    Nothing,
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
        by: By::Tool("mail_accounts"),
    },
    Row {
        part: "Mail",
        action: "Search and filter mail",
        sorted: Sorted::Needed,
        by: By::Tool("mail_search"),
    },
    Row {
        part: "Mail",
        action: "Read a mail or a whole conversation",
        sorted: Sorted::Needed,
        by: By::Tool("mail_read"),
    },
    Row {
        part: "Mail",
        action: "Read attachments",
        sorted: Sorted::Needed,
        by: By::Open("T-1284"),
    },
    Row {
        part: "Mail",
        action: "Mark read / unread",
        sorted: Sorted::Needed,
        by: By::Tool("mail_mark_read"),
    },
    Row {
        part: "Mail",
        action: "Star / unstar",
        sorted: Sorted::Needed,
        by: By::Tool("mail_flag"),
    },
    Row {
        part: "Mail",
        action: "Move to folder",
        sorted: Sorted::Needed,
        by: By::Tool("mail_move"),
    },
    Row {
        part: "Mail",
        action: "Copy to folder",
        sorted: Sorted::Needed,
        by: By::Open("T-1282"),
    },
    Row {
        part: "Mail",
        action: "Add / remove label",
        sorted: Sorted::Needed,
        by: By::Tool("mail_label"),
    },
    Row {
        part: "Mail",
        action: "Archive",
        sorted: Sorted::Needed,
        by: By::Tool("mail_archive"),
    },
    Row {
        part: "Mail",
        action: "Mark as junk",
        sorted: Sorted::Needed,
        by: By::Open("T-1282"),
    },
    Row {
        part: "Mail",
        action: "Move to Trash",
        sorted: Sorted::Needed,
        by: By::Tool("mail_trash"),
    },
    Row {
        part: "Mail",
        action: "Snooze",
        sorted: Sorted::Needed,
        by: By::Open("T-1282"),
    },
    Row {
        part: "Mail",
        action: "Create / rename folder",
        sorted: Sorted::Needed,
        by: By::Open("T-1282"),
    },
    Row {
        part: "Mail",
        action: "Write a draft",
        sorted: Sorted::Needed,
        by: By::Tool("mail_draft"),
    },
    Row {
        part: "Mail",
        action: "Reply / reply all / forward",
        sorted: Sorted::Needed,
        by: By::Tool("mail_reply"),
    },
    Row {
        part: "Mail",
        action: "Send (asks first)",
        sorted: Sorted::Needed,
        by: By::Tool("mail_send"),
    },
    Row {
        part: "Mail",
        action: "Send later",
        sorted: Sorted::Needed,
        by: By::Open("T-1283"),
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
        by: By::Open("T-1284"),
    },
    Row {
        part: "Mail",
        action: "Attach files",
        sorted: Sorted::Rare,
        by: By::Open("T-1283"),
    },
    Row {
        part: "Mail",
        action: "Mark whole folder as read",
        sorted: Sorted::Rare,
        by: By::Open("T-1282"),
    },
    Row {
        part: "Mail",
        action: "Contacts",
        sorted: Sorted::Rare,
        by: By::Open("T-1284"),
    },
    Row {
        part: "Mail",
        action: "Filter rules",
        sorted: Sorted::Rare,
        by: By::Open("T-1284"),
    },
    Row {
        part: "Mail",
        action: "Saved searches",
        sorted: Sorted::Rare,
        by: By::Open("T-1284"),
    },
    Row {
        part: "Mail",
        action: "Delete for good (always asks)",
        sorted: Sorted::Rare,
        by: By::Tool("mail_delete"),
    },
    Row {
        part: "Mail",
        action: "Delete a folder (always asks)",
        sorted: Sorted::Rare,
        by: By::Open("T-1282"),
    },
    Row {
        part: "Mail",
        action: "Check for new mail",
        sorted: Sorted::Rare,
        by: By::Open("T-1284"),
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
        by: By::Tool("calendar_calendars"),
    },
    Row {
        part: "Calendar",
        action: "Show and search events",
        sorted: Sorted::Needed,
        by: By::Tool("calendar_list"),
    },
    Row {
        part: "Calendar",
        action: "Find free time",
        sorted: Sorted::Needed,
        by: By::Tool("calendar_free_slots"),
    },
    Row {
        part: "Calendar",
        action: "Create event",
        sorted: Sorted::Needed,
        by: By::Tool("calendar_create"),
    },
    Row {
        part: "Calendar",
        action: "Change event",
        sorted: Sorted::Needed,
        by: By::Tool("calendar_update"),
    },
    Row {
        part: "Calendar",
        action: "Repeating events (one or all)",
        sorted: Sorted::Needed,
        by: By::Open("T-1285"),
    },
    Row {
        part: "Calendar",
        action: "Move / copy to another calendar",
        sorted: Sorted::Needed,
        by: By::Open("T-1285"),
    },
    Row {
        part: "Calendar",
        action: "Duplicate",
        sorted: Sorted::Needed,
        by: By::Open("T-1285"),
    },
    Row {
        part: "Calendar",
        action: "Reminders",
        sorted: Sorted::Needed,
        by: By::Tool("calendar_update"),
    },
    Row {
        part: "Calendar",
        action: "Invite guests (asks first)",
        sorted: Sorted::Needed,
        by: By::Open("T-1286"),
    },
    Row {
        part: "Calendar",
        action: "Answer invitations (asks first)",
        sorted: Sorted::Needed,
        by: By::Tool("calendar_respond"),
    },
    Row {
        part: "Calendar",
        action: "Delete event (always asks)",
        sorted: Sorted::Needed,
        by: By::Tool("calendar_delete"),
    },
    // Calendar: useful, but rare
    Row {
        part: "Calendar",
        action: "Add Google Meet or meeting room",
        sorted: Sorted::Rare,
        by: By::Open("T-1285"),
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
        by: By::Open("T-1286"),
    },
    Row {
        part: "Calendar",
        action: "Show or hide calendars",
        sorted: Sorted::Rare,
        by: By::Open("T-1286"),
    },
    Row {
        part: "Calendar",
        action: "Sync now",
        sorted: Sorted::Rare,
        by: By::Open("T-1286"),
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
        by: By::Tool("tabs_list"),
    },
    Row {
        part: "Browser",
        action: "Open, show, close tabs",
        sorted: Sorted::Needed,
        by: By::Tool("open_tab"),
    },
    Row {
        part: "Browser",
        action: "Read a page",
        sorted: Sorted::Needed,
        by: By::Tool("page_read"),
    },
    Row {
        part: "Browser",
        action: "Click, type, choose, scroll on a page",
        sorted: Sorted::Needed,
        by: By::Tool("browse_click"),
    },
    Row {
        part: "Browser",
        action: "Go to a page, back, reload",
        sorted: Sorted::Needed,
        by: By::Open("T-1287"),
    },
    Row {
        part: "Browser",
        action: "Tab groups: create, name, add, remove",
        sorted: Sorted::Needed,
        by: By::Open("T-1287"),
    },
    Row {
        part: "Browser",
        action: "Move tabs to a Space",
        sorted: Sorted::Needed,
        by: By::Open("T-1287"),
    },
    Row {
        part: "Browser",
        action: "Pin, add to Essentials",
        sorted: Sorted::Needed,
        by: By::Open("T-1287"),
    },
    Row {
        part: "Browser",
        action: "Search bookmarks and history",
        sorted: Sorted::Needed,
        by: By::Tool("bookmarks_search"),
    },
    Row {
        part: "Browser",
        action: "Add bookmark",
        sorted: Sorted::Needed,
        by: By::Tool("bookmark_add"),
    },
    Row {
        part: "Browser",
        action: "Reopen closed tab",
        sorted: Sorted::Needed,
        by: By::Open("T-1287"),
    },
    // Browser: useful, but rare
    Row {
        part: "Browser",
        action: "Bookmark folders",
        sorted: Sorted::Rare,
        by: By::Open("T-1288"),
    },
    Row {
        part: "Browser",
        action: "Reading list",
        sorted: Sorted::Rare,
        by: By::Open("T-1288"),
    },
    Row {
        part: "Browser",
        action: "Downloads: pause, resume, open folder",
        sorted: Sorted::Rare,
        by: By::Open("T-1288"),
    },
    Row {
        part: "Browser",
        action: "Create / rename Space",
        sorted: Sorted::Rare,
        by: By::Open("T-1287"),
    },
    Row {
        part: "Browser",
        action: "Duplicate, mute, put to sleep",
        sorted: Sorted::Rare,
        by: By::Open("T-1287"),
    },
    Row {
        part: "Browser",
        action: "Split view",
        sorted: Sorted::Rare,
        by: By::Open("T-1287"),
    },
    Row {
        part: "Browser",
        action: "Screenshot",
        sorted: Sorted::Rare,
        by: By::Open("T-1288"),
    },
    Row {
        part: "Browser",
        action: "Reader text, translate",
        sorted: Sorted::Rare,
        by: By::Open("T-1288"),
    },
    Row {
        part: "Browser",
        action: "Upload a file, date pickers, drag",
        sorted: Sorted::Rare,
        by: By::Open("T-1289"),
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
        by: By::Tool("notes_search"),
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Tasks: list, create, edit, complete",
        sorted: Sorted::Needed,
        by: By::Tool("tasks_list"),
    },
    // Notes, tasks and the rest: useful, but rare
    Row {
        part: "Notes, tasks and the rest",
        action: "Delete note or task (with undo)",
        sorted: Sorted::Rare,
        by: By::Tool("note_delete"),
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
        by: By::Open("T-1293"),
    },
    Row {
        part: "Notes, tasks and the rest",
        action: "Theme and text size",
        sorted: Sorted::Rare,
        by: By::Tool("settings_change"),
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
            (Sorted::Needed | Sorted::Rare, By::Tool(name)) => {
                assert!(
                    !name.is_empty(),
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
