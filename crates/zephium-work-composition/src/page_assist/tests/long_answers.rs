//! Long answers: how many blocks and how much text a reply keeps, and how a long reply ends.

use super::*;
use zephium_page_assist::conversation::MAX_BLOCKS;

/// One round: a short text, then the calls of `names`.
fn round(text: &str, names: &[&str]) -> Turn {
    Turn {
        tools: names
            .iter()
            .map(|name| ((*name).to_owned(), tool_args()))
            .collect(),
        ..say(text)
    }
}

/// Fills reply 2 with finished blocks until it holds `count`.
async fn fill_to(h: &Harness, count: usize) {
    let conversation = h.conversation().await;
    for block in h.blocks().await.len()..count {
        let value = PageAssistBlockV1::Steps { steps: Vec::new() };
        let block = u16::try_from(block).unwrap();
        assert!(h
            .service
            .apply(&conversation, 2, PageAssistEventV1::Block { block, value }));
    }
}

fn noted(h: &Harness, words: &str) -> usize {
    let notes = h.notes.0.lock().unwrap();
    notes.iter().filter(|note| note.contains(words)).count()
}

fn last_text(blocks: &[PageAssistBlockV1]) -> &str {
    match blocks.last() {
        Some(PageAssistBlockV1::Text { text, .. }) => text,
        other => panic!("the answer does not end with a text: {other:?}"),
    }
}

#[tokio::test]
async fn thirty_asking_rounds_show_every_card_and_end_done() {
    let mut turns: Vec<Turn> = (0..30)
        .map(|_| round("Next one.", &["calendar_change"]))
        .collect();
    turns.push(say("All thirty are done."));
    let h = harness(turns);
    let tools = fake_tools(&h);
    ask_in(&h, SPACE, TAB, "Add them all").await.unwrap();
    for index in 0..30_u16 {
        let block = index * 2 + 1;
        asking(&h, usize::from(block)).await;
        assert!(answer(&h, block, PageAssistDecisionV1::Approve).await);
    }
    h.settle().await;
    assert_eq!(h.state().await, PageAssistReplyStateV1::Done);
    assert_eq!(tools.runs().len(), 30);
    let blocks = h.blocks().await;
    assert_eq!(blocks.len(), 61);
    assert_eq!(last_text(&blocks), "All thirty are done.");
    assert_eq!(noted(&h, "waiting for the person block="), 30);
    assert_eq!(noted(&h, "answered after_ms="), 30);
    assert_eq!(noted(&h, "block refused"), 0);
}

#[tokio::test]
async fn an_answer_that_gets_full_ends_with_a_text_and_no_waiting() {
    let h = harness(vec![
        round("First.", &["calendar_change"]),
        // Its text takes the eighth-last block, so its tools find no room.
        round("Second.", &["calendar_change", "notes_read"]),
        say("One is done, two are left."),
        say("Never asked for."),
    ]);
    let tools = fake_tools(&h);
    ask_in(&h, SPACE, TAB, "Add them all").await.unwrap();
    asking(&h, 1).await;
    fill_to(&h, MAX_BLOCKS - 8).await;
    assert!(answer(&h, 1, PageAssistDecisionV1::Approve).await);
    h.settle().await;
    assert_eq!(h.state().await, PageAssistReplyStateV1::Done);
    assert_eq!(tools.runs().len(), 1, "only the approved tool ran");
    assert_eq!(noted(&h, "waiting for the person"), 1);
    assert_eq!(h.requests().len(), 3);
    let (content, is_error) = h.tool_result(2);
    assert!(is_error && content.contains("did not run"), "{content}");
    let request = h.request_text(2);
    assert!(request.contains("Stop using tools now."), "{request}");
    assert!(request.contains("\"continue\""), "{request}");
    assert_eq!(last_text(&h.blocks().await), "One is done, two are left.");
}

#[tokio::test]
async fn tools_called_after_the_sum_up_request_do_not_run() {
    let h = harness(vec![
        round("First.", &["calendar_change"]),
        round("Still going.", &["notes_read"]),
        say("Never asked for."),
    ]);
    let tools = fake_tools(&h);
    ask_in(&h, SPACE, TAB, "Add them all").await.unwrap();
    asking(&h, 1).await;
    fill_to(&h, MAX_BLOCKS - 2).await;
    assert!(answer(&h, 1, PageAssistDecisionV1::Approve).await);
    h.settle().await;
    assert_eq!(h.state().await, PageAssistReplyStateV1::Done);
    assert_eq!(h.requests().len(), 2);
    assert_eq!(tools.runs().len(), 1);
    assert_eq!(last_text(&h.blocks().await), "Still going.");
}

#[tokio::test]
async fn a_refused_block_never_runs_a_tool_or_waits() {
    let h = harness(vec![say("Hello.")]);
    let tools = fake_tools(&h);
    h.ask("Hello", false).await.unwrap();
    h.settle().await;
    // One place is left, and it belongs to the closing text.
    fill_to(&h, MAX_BLOCKS - 1).await;
    let reply = agent::Reply {
        service: h.service.clone(),
        conversation: h.conversation().await,
        space: SPACE.into(),
        profile: profile(),
        reply: 2,
        words: String::new(),
        suggestion: None,
        attachments: Vec::new(),
        cancel: Arc::new(Cancel::default()),
        leased: Arc::new(AtomicBool::new(false)),
        took_over: Arc::new(AtomicBool::new(false)),
        glowing: Mutex::new(Vec::new()),
    };
    // The first runs unasked, the other two would ask.
    for name in ["notes_read", "calendar_change", "notes_delete"] {
        let call = WorkModelToolCall {
            id: "call-0".into(),
            name: name.into(),
            arguments: tool_args(),
        };
        let mut text = agent::Text::default();
        let run = app_run::run(&reply, &mut text, &call);
        let outcome = tokio::time::timeout(Duration::from_secs(2), run)
            .await
            .expect("it does not wait for a card nobody sees");
        assert_eq!(outcome, Some(Err(agent::NOT_SHOWN.to_owned())), "{name}");
    }
    assert_eq!(tools.previews().len(), 3);
    assert!(tools.runs().is_empty());
    assert_eq!(h.blocks().await.len(), MAX_BLOCKS - 1);
    assert_eq!(noted(&h, "block refused at=199"), 3);
    assert_eq!(noted(&h, "waiting for the person"), 0);
}

#[tokio::test]
async fn stop_while_a_late_card_waits_ends_at_once() {
    let h = harness(vec![
        round("One.", &["calendar_change"]),
        round("Two.", &["calendar_change"]),
        say("Never said."),
    ]);
    let tools = fake_tools(&h);
    ask_in(&h, SPACE, TAB, "Add them").await.unwrap();
    asking(&h, 1).await;
    assert!(answer(&h, 1, PageAssistDecisionV1::Approve).await);
    asking(&h, 3).await;
    assert!(h.service.stop(SPACE));
    h.settle().await;
    assert_eq!(h.state().await, PageAssistReplyStateV1::Cancelled);
    assert_eq!(tools.runs().len(), 1);
    assert_eq!(h.requests().len(), 2);
    assert_eq!(noted(&h, "waiting for the person"), 2);
    assert_eq!(noted(&h, "answered after_ms="), 1);
}
