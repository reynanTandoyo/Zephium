//! Lookups: what the AI looked up in a chat and what it keeps of it.

use super::*;
use zephium_page_assist::lookups::{Entry, STOPPED};

const FOLDERS: &str = "FOLDER-LIST: INBOX, Archive";
const OLDER: &str = "from before a later change";

/// A chat that may run its tools without asking and has yes to the notice.
async fn chat(turns: Vec<Turn>) -> (Harness, Arc<FakeAppTools>) {
    let h = harness(turns);
    let tools = fake_tools(&h);
    *tools.output.lock().unwrap() = FOLDERS.into();
    h.service.accept_mail_notice("open_ai");
    set_mode(&h, "always_allow").await;
    (h, tools)
}

/// Asks once more and returns the texts of the new message.
async fn next_message(h: &Harness) -> Vec<String> {
    let index = h.requests().len();
    ask_in(h, SPACE, TAB, "And now?").await.unwrap();
    h.settle().await;
    match h.requests()[index].messages.last() {
        Some(WorkModelMessage::User(parts)) => parts
            .iter()
            .filter_map(|part| match part {
                WorkModelPart::Text(text) => Some(text.clone()),
                _ => None,
            })
            .collect(),
        other => panic!("not the person's message: {other:?}"),
    }
}

#[tokio::test]
async fn the_next_message_holds_the_folder_list_once_in_a_fence_and_it_is_not_saved() {
    let (h, _tools) = chat(vec![
        tool("mail_read", tool_args()),
        say("Two folders."),
        say("Still two."),
        say("Yes."),
    ])
    .await;
    ask_in(&h, SPACE, TAB, "Which folders?").await.unwrap();
    h.settle().await;
    let parts = next_message(&h).await;
    assert_eq!(parts.len(), 2);
    assert!(parts[0].starts_with("<<<TOOL mail_read\n"), "{}", parts[0]);
    assert!(parts[0].ends_with("\nTOOL>>>"));
    assert!(parts[0].contains(FOLDERS));
    assert_eq!(parts[1], "And now?");
    assert_eq!(h.request_text(2).matches(FOLDERS).count(), 1);
    // One message later the list is again only in the new message.
    assert!(next_message(&h).await[0].contains(FOLDERS));
    assert_eq!(h.request_text(3).matches(FOLDERS).count(), 1);

    let id = h.conversation().await;
    let stored = h.sessions.load(&profile(), &id).expect("a saved chat");
    assert!(!stored.messages.is_empty());
    assert!(!stored.messages.concat().contains("FOLDER-LIST"));
}

#[tokio::test]
async fn a_stopped_answer_keeps_what_it_found() {
    let hanging = Turn {
        hang: true,
        ..Turn::default()
    };
    let (h, _tools) = chat(vec![
        tool("mail_read", tool_args()),
        hanging,
        say("Two folders."),
    ])
    .await;
    ask_in(&h, SPACE, TAB, "Which folders?").await.unwrap();
    for _ in 0..400 {
        if h.requests().len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(h.service.stop(SPACE));
    h.settle().await;
    assert!(next_message(&h).await[0].contains(FOLDERS));
    assert_eq!(h.request_text(2).matches(FOLDERS).count(), 1);
}

#[tokio::test]
async fn a_stopped_change_is_listed_with_how_much_was_done() {
    let (h, _tools) = stopped_run(
        "mail_trash",
        five_hundred_mails(),
        |tools| *tools.hang_after.lock().unwrap() = 50,
        |tools| !tools.runs().is_empty(),
    )
    .await;
    let earlier = next_message(&h).await.remove(0);
    assert!(earlier.starts_with("<<<TOOL mail_trash\n"), "{earlier}");
    assert!(earlier.contains(STOPPED), "{earlier}");
    assert!(earlier.contains("Done before that: 50"), "{earlier}");
}

#[tokio::test]
async fn a_move_is_listed_and_marks_the_mail_list() {
    let (h, _tools) = chat(vec![
        tool("mail_read", tool_args()),
        tool("mail_trash", json!({"ids": [1]})),
        say("Moved."),
        say("One mail."),
    ])
    .await;
    ask_in(&h, SPACE, TAB, "Move it").await.unwrap();
    // The chat has read mail, so the change asks.
    asking(&h, 1).await;
    assert!(answer(&h, 1, PageAssistDecisionV1::Approve).await);
    h.settle().await;
    let earlier = next_message(&h).await.remove(0);
    let (list, moved) = earlier
        .split_once("<<<TOOL mail_trash")
        .expect("the move is listed");
    assert!(list.contains(OLDER) && list.contains(FOLDERS), "{list}");
    assert!(!moved.contains(OLDER), "{moved}");
}

#[tokio::test]
async fn another_ai_app_gets_no_mail_entries() {
    let (h, _tools) = chat(vec![
        tool("notes_read", tool_args()),
        tool("mail_read", tool_args()),
        say("Read."),
        say("Hello."),
    ])
    .await;
    ask_in(&h, SPACE, TAB, "Read both").await.unwrap();
    h.settle().await;
    h.models.entry.lock().unwrap().model.provider = WorkModelProvider::Anthropic;
    let earlier = next_message(&h).await.remove(0);
    assert!(earlier.contains("<<<TOOL notes_read"), "{earlier}");
    assert!(!earlier.contains("mail_read"), "{earlier}");
}

/// Puts mail back and refuses everything else.
struct MailBack;

impl undo::UndoExecutor for MailBack {
    fn restore_setting(&self, _key: &str, _previous: Option<&str>) -> bool {
        false
    }
    fn delete_bookmark(&self, _id: &str) -> bool {
        false
    }
    fn restore_bookmark(&self, _removed: &undo::RemovedBookmark) -> bool {
        false
    }
    fn rename_bookmark(&self, _id: i64, _title: &str) -> bool {
        false
    }
    fn move_bookmarks_back(&self, _moved: &[undo::BookmarkPlace]) -> bool {
        false
    }
    fn delete_note(&self, _id: &str) -> bool {
        false
    }
    fn delete_task(&self, _id: &str) -> bool {
        false
    }
    fn focus_tab(&self, _tab_id: &str) -> bool {
        false
    }
    fn restore_note(&self, _id: &str) -> bool {
        false
    }
    fn restore_task(&self, _id: &str) -> bool {
        false
    }
    fn move_mail_back(&self, _moves: &[undo::MovedMail]) -> bool {
        true
    }
    fn restore_mail_flags(&self, _flags: &[undo::MailFlags]) -> bool {
        false
    }
    fn restore_tabs(&self, _layout: &undo::TabLayout) -> bool {
        false
    }
    fn restore_calendar(
        &self,
        _delete: &[undo::CalendarCreated],
        _restore: &[undo::CalendarBefore],
    ) -> bool {
        false
    }
}

#[tokio::test]
async fn an_undone_move_says_so() {
    let looked_up = Arc::new(Notify::new());
    let (h, _tools) = stopped_run(
        "mail_trash",
        five_hundred_mails(),
        |tools| *tools.looked_up.lock().unwrap() = Some(looked_up.clone()),
        |tools| tools.moved.load(Ordering::Relaxed) == 1,
    )
    .await;
    looked_up.notify_one();
    let mut undo_id = None;
    for _ in 0..400 {
        undo_id = row_of(&card_at(&h, 0).await, "undo_id");
        if undo_id.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let id = h.conversation().await;
    let undone = h
        .service
        .undo_change(&id, &undo_id.expect("an undo record"), &MailBack);
    assert!(undone.is_ok(), "{undone:?}");
    let earlier = next_message(&h).await.remove(0);
    assert!(earlier.contains("undone by the person"), "{earlier}");
}

#[tokio::test]
async fn a_compaction_drops_what_its_summary_covers() {
    let h = harness(vec![say(GOOD_SUMMARY)]);
    seed_long_chat(&h, "long", 30, 4_000);
    assert!(h.service.open(SPACE, "long"));
    let before = h.service.replay_tokens("long");
    // The summary covers the replies up to 52.
    for (reply, text) in [(52, "COVERED"), (54, "KEPT")] {
        let entry = Entry {
            reply,
            app: "open_ai".into(),
            tool: "notes_read".into(),
            args: text.into(),
            source: PageAssistToolSourceV1::Notes,
            change: false,
            at_ms: 0,
            text: text.into(),
            outdated: false,
            undone: false,
        };
        h.service.remember("long", entry, false, None);
    }
    assert!(h.service.replay_tokens("long") > before);
    assert_eq!(h.service.compact(SPACE, "long").await, Ok(()));
    let kept = h.service.remembered("long", "open_ai", 0).unwrap();
    assert!(kept.contains("KEPT") && !kept.contains("COVERED"), "{kept}");
}
