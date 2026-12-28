//! A closed panel: what a running answer does when its panel is closed.

use super::*;

fn hanging() -> Turn {
    Turn {
        deltas: vec!["Thinking".into()],
        hang: true,
        ..Turn::default()
    }
}

#[tokio::test]
async fn an_answer_finishes_while_the_panel_is_closed() {
    let h = harness(vec![say("Still here.")]);
    h.ask("Long one", true).await.unwrap();
    let id = h.conversation().await;
    assert!(h.service.state().running.contains_key(&id));
    h.service.close(SPACE);
    h.settle().await;
    assert_eq!(h.conversation().await, id);
    assert_eq!(h.state().await, PageAssistReplyStateV1::Done);
    assert_eq!(text_of(&h.blocks().await), "Still here.");
}

#[tokio::test]
async fn a_card_asked_of_a_closed_panel_runs_once_after_yes() {
    let h = harness(vec![tool("calendar_change", tool_args()), say("Done.")]);
    let tools = fake_tools(&h);
    ask_in(&h, SPACE, TAB, "Add lunch").await.unwrap();
    asking(&h, 0).await;
    h.service.close(SPACE);
    assert!(tools.runs().is_empty());
    assert!(answer(&h, 0, PageAssistDecisionV1::Approve).await);
    h.settle().await;
    assert_eq!(tools.runs().len(), 1);
    assert_eq!(card_at(&h, 0).await.state, PageAssistToolStateV1::Done);
}

#[tokio::test]
async fn stop_from_the_reopened_panel_ends_the_answer() {
    let h = harness(vec![hanging()]);
    h.ask("Long one", true).await.unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    h.service.close(SPACE);
    h.conversation().await;
    assert!(h.service.stop(SPACE));
    h.settle().await;
    assert!(h.client.dropped.load(Ordering::Acquire));
    assert_eq!(h.state().await, PageAssistReplyStateV1::Cancelled);
}

#[tokio::test]
async fn global_stop_ends_a_chat_whose_panel_is_closed() {
    let h = harness(vec![hanging()]);
    h.ask("Long one", true).await.unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    h.service.close(SPACE);
    h.service.global_stop();
    assert!(h.service.state().running.is_empty());
    for _ in 0..400 {
        if h.client.dropped.load(Ordering::Acquire) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(h.client.dropped.load(Ordering::Acquire));
}

#[tokio::test]
async fn a_running_chat_of_a_closed_panel_stays_in_memory() {
    let h = harness(vec![hanging()]);
    h.ask("Long one", true).await.unwrap();
    let first = h.conversation().await;
    h.service.close(SPACE);
    // Other chats take the Space over, so only running keeps `first`.
    for index in 0..14 {
        let id = format!("other-{index}");
        let body = serde_json::to_string(&exchange(1, "hi", "there")[0]).unwrap();
        assert_eq!(
            h.sessions.save(&profile(), &id, SPACE, "t", 0, &[body]),
            SaveResult::Saved
        );
        assert!(h.service.open(SPACE, &id));
        if index == 0 {
            h.service.state().live.get_mut(&first).unwrap().touched = 0;
        }
    }
    assert!(h.service.state().live.contains_key(&first));
    assert!(h.service.state().running.contains_key(&first));
    h.service.global_stop();
}
