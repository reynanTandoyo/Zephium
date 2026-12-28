//! One conversation: the person's messages and the assistant's replies, and every
//! change to them as numbered events. The snapshot the panel reads and the
//! form that is stored are the same value.
use crate::ipc::{
    PageAssistAttachmentV1 as Attachment, PageAssistBlockV1 as Block,
    PageAssistChangedV1 as Changed, PageAssistConversationV1 as View, PageAssistEventV1 as Event,
    PageAssistMessageV1 as Message, PageAssistReplyStateV1 as ReplyState,
    PageAssistSuggestionV1 as Suggestion, PageAssistToolSourceV1 as ToolSource,
};
use crate::text;

/// Most messages the view holds (what the panel shows); older ones move to the
/// archive in pairs and stay stored.
pub const MAX_MESSAGES: usize = 160;
/// The text a reply built from Mail keeps in storage in place of its answer.
pub const MAIL_ANSWER_NOT_SAVED: &str = "Answer built from Mail is not saved.";
/// Most blocks one reply holds.
pub const MAX_BLOCKS: usize = 200;
/// Longest text block, in bytes.
pub const MAX_TEXT_BYTES: usize = 24 * 1024;
/// Most text the text blocks of one reply hold together, in bytes. A stored
/// message may have 1 MiB (assist_sessions.rs, MAX_MESSAGE_BYTES); this bound
/// leaves room for the tool cards and the rest of the message.
pub const MAX_REPLY_TEXT_BYTES: usize = 640 * 1024;
/// Longest title, in characters.
pub const MAX_TITLE_CHARS: usize = 60;

/// A copy of `view` for storage: every attachment keeps its kind and label
/// (page title, picked element, host, mail count) but a selection loses the
/// text it quotes. The live conversation is not touched.
pub fn without_attachment_text(view: &View) -> View {
    let mut copy = view.clone();
    for message in &mut copy.messages {
        if let Message::Person { attachments, .. } = message {
            for attachment in attachments {
                if let Attachment::Selection { excerpt, .. } = attachment {
                    excerpt.clear();
                }
            }
        }
    }
    copy
}

/// Whether any message of `view` carries mail the person pointed at.
pub fn has_mail(view: &View) -> bool {
    view.messages.iter().any(|message| match message {
        Message::Person { attachments, .. } => attachments
            .iter()
            .any(|attachment| matches!(attachment, Attachment::Mail { .. })),
        Message::Reply { .. } => false,
    })
}

/// The bytes of a block's text; a card holds none.
fn text_bytes(block: &Block) -> usize {
    match block {
        Block::Text { text, .. } => text.len(),
        _ => 0,
    }
}

fn mail_tool_block(block: &Block) -> bool {
    matches!(block, Block::Tool { tool } if tool.source == ToolSource::Mail)
}

/// Whether any reply of `view` called a Mail tool, so its answer may carry text
/// read from Mail.
pub fn has_mail_tool(view: &View) -> bool {
    view.messages.iter().any(|message| match message {
        Message::Reply { blocks, .. } => blocks.iter().any(mail_tool_block),
        Message::Person { .. } => false,
    })
}

/// A copy of `view` for storage. Every reply that called a Mail tool keeps only
/// its tool cards, with their rows and body removed, then one plain text block
/// saying the answer is not saved. Other replies and the person's messages are
/// untouched. The live conversation is not changed.
pub fn without_mail_tool_text(view: &View) -> View {
    let mut copy = view.clone();
    for message in &mut copy.messages {
        let Message::Reply { blocks, .. } = message else {
            continue;
        };
        if !blocks.iter().any(mail_tool_block) {
            continue;
        }
        let mut kept: Vec<Block> = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Tool { tool } => {
                    let mut card = tool.clone();
                    card.rows.clear();
                    card.body = None;
                    Some(Block::Tool { tool: card })
                }
                _ => None,
            })
            .collect();
        kept.push(Block::Text {
            text: MAIL_ANSWER_NOT_SAVED.to_owned(),
            cites: Vec::new(),
        });
        *blocks = kept;
    }
    copy
}

/// A conversation and its event counter. `view` holds the newest messages
/// (at most [`MAX_MESSAGES`]); `archive` holds the older ones, oldest first, so
/// that no message of a chat is dropped.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Conversation {
    space: String,
    view: View,
    next: u32,
    archive: Vec<Message>,
    base: u32,
}

/// Settles stored messages: a reply that was still running, waiting or paused is
/// cancelled, and no reply keeps its phase or jumps to a page any more. Returns
/// the next id to hand out, so no new message reuses an id.
fn settle<'a>(messages: impl Iterator<Item = &'a mut Message>) -> u32 {
    let mut next = 1;
    for message in messages {
        match message {
            Message::Person { id, .. } => next = next.max(*id + 1),
            Message::Reply {
                id,
                state,
                phase,
                inert,
                ..
            } => {
                next = next.max(*id + 1);
                *phase = None;
                *inert = true;
                if matches!(
                    state,
                    ReplyState::Working | ReplyState::Waiting | ReplyState::Paused
                ) {
                    *state = ReplyState::Cancelled;
                }
            }
        }
    }
    next
}

impl Conversation {
    /// An empty conversation in `space`.
    pub fn new(id: String, space: String) -> Self {
        Self {
            space,
            view: View {
                id,
                title: None,
                messages: Vec::new(),
                seq: 0,
            },
            next: 1,
            archive: Vec::new(),
            base: 0,
        }
    }

    /// A stored conversation, opened again: nothing in it is still running,
    /// and no earlier reply jumps to a page any more.
    pub fn restore(mut view: View, space: String) -> Self {
        let next = settle(view.messages.iter_mut());
        Self {
            space,
            view,
            next,
            archive: Vec::new(),
            base: 0,
        }
    }

    /// A stored conversation with all its messages, opened again. The newest
    /// messages (at most [`MAX_MESSAGES`], starting on a person message) form the
    /// view and the rest the archive. `base` is how many messages came before
    /// `messages[0]` in the chat. Settled like [`Conversation::restore`].
    pub fn restore_all(
        mut view: View,
        mut messages: Vec<Message>,
        base: u32,
        space: String,
    ) -> Self {
        let mut keep_from = messages.len().saturating_sub(MAX_MESSAGES);
        while keep_from < messages.len() && matches!(messages[keep_from], Message::Reply { .. }) {
            keep_from += 1;
        }
        let mut shown = messages.split_off(keep_from);
        let mut archive = messages;
        let next = settle(archive.iter_mut().chain(shown.iter_mut()));
        view.messages = shown;
        Self {
            space,
            view,
            next,
            archive,
            base,
        }
    }

    /// Its id.
    pub fn id(&self) -> &str {
        &self.view.id
    }

    /// The Space it belongs to.
    pub fn space(&self) -> &str {
        &self.space
    }

    /// The snapshot.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// Whether nothing was said yet.
    pub fn is_empty(&self) -> bool {
        self.view.messages.is_empty()
    }

    /// The messages the view holds (the newest ones), oldest first.
    pub fn messages(&self) -> &[Message] {
        &self.view.messages
    }

    /// Every message of the chat that this conversation holds, oldest first: the
    /// archive, then the view.
    pub fn all_messages(&self) -> impl Iterator<Item = &Message> {
        self.archive.iter().chain(self.view.messages.iter())
    }

    /// How many messages the chat holds in all: the ones before `base`, the
    /// archive and the view.
    pub fn total(&self) -> u32 {
        let held = self.archive.len() + self.view.messages.len();
        self.base
            .saturating_add(u32::try_from(held).unwrap_or(u32::MAX))
    }

    /// How many messages of the chat come before the archive and are not held
    /// here.
    pub fn base(&self) -> u32 {
        self.base
    }

    /// One reply's blocks.
    pub fn blocks(&self, reply: u32) -> Option<&[Block]> {
        self.view.messages.iter().find_map(|message| match message {
            Message::Reply { id, blocks, .. } if *id == reply => Some(blocks.as_slice()),
            _ => None,
        })
    }

    /// The latest reply's id.
    pub fn latest_reply(&self) -> Option<u32> {
        self.view
            .messages
            .iter()
            .rev()
            .find_map(|message| match message {
                Message::Reply { id, .. } => Some(*id),
                Message::Person { .. } => None,
            })
    }

    fn changed(&mut self, reply: u32, kind: Event) -> Changed {
        self.view.seq = self.view.seq.wrapping_add(1);
        Changed {
            space: self.space.clone(),
            conversation: self.view.id.clone(),
            reply,
            seq: self.view.seq,
            kind,
        }
    }

    /// Moves the oldest pair of messages from the view to the archive, until the
    /// view holds at most [`MAX_MESSAGES`]. Nothing is dropped.
    fn trim(&mut self) {
        while self.view.messages.len() > MAX_MESSAGES {
            let oldest = self.view.messages.remove(0);
            self.archive.push(oldest);
            if matches!(self.view.messages.first(), Some(Message::Reply { .. })) {
                let reply = self.view.messages.remove(0);
                self.archive.push(reply);
            }
        }
    }

    /// The person's message joins; the first one names the conversation.
    pub fn say(
        &mut self,
        words: &str,
        suggestion: Option<Suggestion>,
        attachments: Vec<Attachment>,
        title: Option<&str>,
    ) -> Vec<Changed> {
        let id = self.next;
        self.next += 1;
        let message = Message::Person {
            id,
            text: words.to_owned(),
            suggestion,
            attachments,
        };
        self.view.messages.push(message.clone());
        self.trim();
        let mut events = vec![self.changed(
            id,
            Event::Message {
                message: Box::new(message),
            },
        )];
        if self.view.title.is_none() {
            let title = text::bounded(&text::clean(title.unwrap_or(words)), MAX_TITLE_CHARS);
            if !title.is_empty() {
                self.view.title = Some(title.clone());
                events.push(self.changed(0, Event::Titled { title }));
            }
        }
        events
    }

    /// A reply begins, working.
    pub fn begin_reply(&mut self) -> (u32, Changed) {
        let id = self.next;
        self.next += 1;
        let message = Message::Reply {
            id,
            state: ReplyState::Working,
            phase: None,
            blocks: Vec::new(),
            cost: None,
            fault: None,
            inert: false,
        };
        self.view.messages.push(message.clone());
        self.trim();
        let event = self.changed(
            id,
            Event::Message {
                message: Box::new(message),
            },
        );
        (id, event)
    }

    /// Folds `kind` into reply `reply`; none when it does not apply.
    pub fn apply(&mut self, reply: u32, kind: Event) -> Option<Changed> {
        if let Event::Inert = kind {
            let mut changed = false;
            for message in &mut self.view.messages {
                if let Message::Reply { id, inert, .. } = message {
                    if *id <= reply && !*inert {
                        *inert = true;
                        changed = true;
                    }
                }
            }
            return changed.then(|| self.changed(reply, kind));
        }
        let message = self
            .view
            .messages
            .iter_mut()
            .find(|message| matches!(message, Message::Reply { id, .. } if *id == reply))?;
        let Message::Reply {
            state,
            phase,
            blocks,
            cost,
            fault,
            ..
        } = message
        else {
            return None;
        };
        match &kind {
            Event::Phase { phase: next } => *phase = next.clone(),
            // Conversation-wide events (the context meter and the tab strip) are
            // not part of any one reply.
            Event::Context { .. } | Event::Tabs { .. } | Event::SessionState { .. } => return None,
            Event::Text { block, delta } => {
                let index = usize::from(*block);
                // Every check runs before anything is pushed, so a refused
                // delta leaves the reply as it was.
                let held: usize = blocks.iter().map(text_bytes).sum();
                let in_block = match blocks.get(index) {
                    Some(Block::Text { text, .. }) => text.len(),
                    Some(_) => return None,
                    None => 0,
                };
                if held + delta.len() > MAX_REPLY_TEXT_BYTES
                    || in_block + delta.len() > MAX_TEXT_BYTES
                {
                    return None;
                }
                if index == blocks.len() && index < MAX_BLOCKS {
                    blocks.push(Block::Text {
                        text: String::new(),
                        cites: Vec::new(),
                    });
                }
                let Some(Block::Text { text, .. }) = blocks.get_mut(index) else {
                    return None;
                };
                text.push_str(delta);
            }
            Event::Cites { block, cites: next } => match blocks.get_mut(usize::from(*block)) {
                Some(Block::Text { cites, .. }) => *cites = next.clone(),
                _ => return None,
            },
            Event::Block { block, value } => {
                let index = usize::from(*block);
                if matches!(value, Block::Text { .. }) {
                    return None;
                }
                match index.cmp(&blocks.len()) {
                    std::cmp::Ordering::Less => blocks[index] = value.clone(),
                    std::cmp::Ordering::Equal if index < MAX_BLOCKS => blocks.push(value.clone()),
                    _ => return None,
                }
            }
            Event::State { state: next } => *state = *next,
            Event::Done { cost: next } => {
                *state = ReplyState::Done;
                *phase = None;
                *cost = next.clone();
            }
            Event::Cost { cost: next } => *cost = Some(next.clone()),
            Event::Failed { fault: next } => {
                *state = ReplyState::Failed;
                *phase = None;
                *fault = Some(*next);
            }
            Event::Cancelled => {
                *state = ReplyState::Cancelled;
                *phase = None;
            }
            Event::Message { .. } | Event::Titled { .. } | Event::Invalidated | Event::Inert => {
                return None;
            }
        }
        Some(self.changed(reply, kind))
    }

    /// The next block index of `reply`.
    pub fn next_block(&self, reply: u32) -> u16 {
        self.blocks(reply)
            .map_or(0, |blocks| u16::try_from(blocks.len()).unwrap_or(u16::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{
        PageAssistCostV1 as Cost, PageAssistFaultV1 as Fault, PageAssistPreviewRowV1,
        PageAssistRiskV1, PageAssistToolStateV1, PageAssistToolV1,
    };

    fn conversation() -> Conversation {
        Conversation::new("c1".into(), "space".into())
    }

    #[test]
    fn a_message_and_its_reply_fold_their_events_in_order() {
        let mut c = conversation();
        let said = c.say("What's worth reading?", None, Vec::new(), None);
        assert_eq!(said.len(), 2, "the first message names the conversation");
        assert_eq!(c.view().title.as_deref(), Some("What's worth reading?"));
        let (reply, started) = c.begin_reply();
        assert_eq!(started.seq, 3);
        let text = |delta: &str| Event::Text {
            block: 0,
            delta: delta.into(),
        };
        assert!(c.apply(reply, text("Three ")).is_some());
        assert!(c.apply(reply, text("stand out")).is_some());
        assert!(c
            .apply(
                reply,
                Event::Done {
                    cost: Some(Cost::Local { model: "m".into() })
                }
            )
            .is_some());
        let Message::Reply { blocks, state, .. } = &c.messages()[1] else {
            panic!()
        };
        assert_eq!(*state, ReplyState::Done);
        assert_eq!(
            blocks[0],
            Block::Text {
                text: "Three stand out".into(),
                cites: vec![]
            }
        );
        assert_eq!(c.view().seq, 6);
        assert_eq!(c.say("Open all three", None, Vec::new(), None).len(), 1);
    }

    #[test]
    fn blocks_only_append_in_order_and_text_stays_text() {
        let mut c = conversation();
        let (reply, _) = c.begin_reply();
        let gap = Event::Text {
            block: 3,
            delta: "x".into(),
        };
        assert!(c.apply(reply, gap).is_none());
        let paused = Event::Block {
            block: 0,
            value: Block::Paused {
                reason: crate::ipc::PageAssistPauseV1::TookOver,
            },
        };
        assert!(c.apply(reply, paused).is_some());
        let into_paused = Event::Text {
            block: 0,
            delta: "x".into(),
        };
        assert!(c.apply(reply, into_paused).is_none());
        let forged = Event::Block {
            block: 1,
            value: Block::Text {
                text: "x".into(),
                cites: vec![],
            },
        };
        assert!(c.apply(reply, forged).is_none());
        assert!(c.apply(99, Event::Cancelled).is_none());
    }

    #[test]
    fn block_199_is_kept_and_block_200_is_refused() {
        let mut c = conversation();
        let (reply, _) = c.begin_reply();
        let tool_at = |block: u16| Event::Block {
            block,
            value: Block::Tool {
                tool: card(ToolSource::Browser, Some("page text")),
            },
        };
        for block in 0..199 {
            assert!(c.apply(reply, tool_at(block)).is_some(), "block {block}");
        }
        assert!(c.apply(reply, tool_at(199)).is_some(), "block 199 is kept");
        assert!(
            c.apply(reply, tool_at(200)).is_none(),
            "block 200 is refused"
        );
        assert_eq!(c.blocks(reply).map(<[Block]>::len), Some(200));
    }

    #[test]
    fn text_over_the_reply_total_is_refused_and_leaves_no_block() {
        let mut c = conversation();
        let (reply, _) = c.begin_reply();
        let full = "x".repeat(MAX_TEXT_BYTES);
        // 26 full blocks hold 624 KiB; the reply total is 640 KiB.
        for block in 0..26u16 {
            let delta = Event::Text {
                block,
                delta: full.clone(),
            };
            assert!(c.apply(reply, delta).is_some(), "block {block}");
        }
        let next = Event::Text {
            block: 26,
            delta: full.clone(),
        };
        assert!(c.apply(reply, next).is_none(), "a 27th full block is over");
        assert_eq!(c.blocks(reply).map(<[Block]>::len), Some(26));
        // Exactly the total is kept; one more byte is refused.
        let fits = Event::Text {
            block: 26,
            delta: "y".repeat(16 * 1024),
        };
        assert!(c.apply(reply, fits).is_some());
        let over = Event::Text {
            block: 26,
            delta: "z".into(),
        };
        assert!(c.apply(reply, over).is_none());
        assert_eq!(c.blocks(reply).map(<[Block]>::len), Some(27));
    }

    #[test]
    fn restore_leaves_nothing_running_and_every_reply_inert() {
        let mut c = conversation();
        c.say("hi", None, Vec::new(), None);
        let (reply, _) = c.begin_reply();
        c.apply(
            reply,
            Event::Failed {
                fault: Fault::NoAnswer,
            },
        );
        let (_, _) = c.begin_reply();
        let restored = Conversation::restore(c.view().clone(), "space".into());
        assert!(restored.messages().iter().all(|message| match message {
            Message::Reply { state, inert, .. } => *inert && !matches!(state, ReplyState::Working),
            Message::Person { .. } => true,
        }));
        let mut restored = restored;
        let (next, _) = restored.begin_reply();
        assert_eq!(next, 4);
    }

    #[test]
    fn no_message_is_dropped_and_the_view_keeps_its_pairs() {
        let mut c = conversation();
        for _ in 0..200 {
            c.say("q", None, Vec::new(), None);
            c.begin_reply();
        }
        assert!(c.messages().len() <= MAX_MESSAGES);
        assert!(matches!(c.messages()[0], Message::Person { .. }));
        assert_eq!(c.total(), 400);
        let all: Vec<&Message> = c.all_messages().collect();
        assert_eq!(all.len(), 400);
        assert!(matches!(all[0], Message::Person { id: 1, .. }));
        assert!(matches!(all[399], Message::Reply { .. }));
    }

    #[test]
    fn restore_all_splits_a_long_chat_into_view_and_archive() {
        let mut c = conversation();
        for _ in 0..250 {
            c.say("q", None, Vec::new(), None);
            c.begin_reply();
        }
        let all: Vec<Message> = c.all_messages().cloned().collect();
        assert_eq!(all.len(), 500);
        let mut restored = Conversation::restore_all(c.view().clone(), all, 40, "space".into());
        assert_eq!(restored.messages().len(), MAX_MESSAGES);
        assert!(matches!(restored.messages()[0], Message::Person { .. }));
        assert_eq!(restored.base(), 40);
        assert_eq!(restored.total(), 540);
        let highest = restored
            .all_messages()
            .map(|message| match message {
                Message::Person { id, .. } | Message::Reply { id, .. } => *id,
            })
            .max()
            .unwrap_or(0);
        let (next, _) = restored.begin_reply();
        assert!(next > highest);
    }

    fn card(source: ToolSource, body: Option<&str>) -> PageAssistToolV1 {
        PageAssistToolV1 {
            name: "mail_read".into(),
            source,
            risk: PageAssistRiskV1::ReadPrivate,
            label: "Read a message".into(),
            rows: vec![PageAssistPreviewRowV1 {
                label: "From".into(),
                value: "Ann".into(),
            }],
            body: body.map(str::to_owned),
            state: PageAssistToolStateV1::Done,
            reason: None,
        }
    }

    #[test]
    fn a_reply_that_read_mail_is_found_and_its_text_stripped() {
        let mut c = conversation();
        c.say("read my mail", None, Vec::new(), None);
        let (reply, _) = c.begin_reply();
        c.apply(
            reply,
            Event::Block {
                block: 0,
                value: Block::Tool {
                    tool: card(ToolSource::Mail, Some("MAILMARKER secret body")),
                },
            },
        );
        c.apply(
            reply,
            Event::Text {
                block: 1,
                delta: "The MAILMARKER summary".into(),
            },
        );
        c.say("and the page", None, Vec::new(), None);
        let (page, _) = c.begin_reply();
        c.apply(
            page,
            Event::Block {
                block: 0,
                value: Block::Tool {
                    tool: card(ToolSource::Browser, Some("page text")),
                },
            },
        );
        assert!(has_mail_tool(c.view()));

        let stored = without_mail_tool_text(c.view());
        let rendered = format!("{stored:?}");
        assert!(!rendered.contains("MAILMARKER"));
        assert!(rendered.contains(MAIL_ANSWER_NOT_SAVED));
        assert!(rendered.contains("page text"));
        assert!(matches!(stored.messages[0], Message::Person { .. }));
        // The live conversation keeps its text.
        assert!(format!("{:?}", c.view()).contains("MAILMARKER"));

        let mut page_only = conversation();
        page_only.say("hi", None, Vec::new(), None);
        let (only, _) = page_only.begin_reply();
        page_only.apply(
            only,
            Event::Block {
                block: 0,
                value: Block::Tool {
                    tool: card(ToolSource::Browser, Some("page text")),
                },
            },
        );
        assert!(!has_mail_tool(page_only.view()));
    }

    #[test]
    fn inert_marks_earlier_replies_once() {
        let mut c = conversation();
        let (first, _) = c.begin_reply();
        let (second, _) = c.begin_reply();
        assert!(c.apply(first, Event::Inert).is_some());
        assert!(c.apply(first, Event::Inert).is_none());
        assert!(c.apply(second, Event::Inert).is_some());
    }

    #[test]
    fn a_stored_copy_keeps_labels_and_drops_selection_text() {
        use crate::ipc::MailScopeV1;
        let mut c = conversation();
        c.say(
            "Look",
            None,
            vec![
                Attachment::Page {
                    tab: "t1".into(),
                    host: "example.com".into(),
                    title: "Pricing".into(),
                },
                Attachment::Selection {
                    tab: "t1".into(),
                    excerpt: "secret quoted words".into(),
                    host: "example.com".into(),
                },
                Attachment::Mail {
                    scope: MailScopeV1::Message,
                    count: 1,
                },
            ],
            Some("Look"),
        );
        assert!(has_mail(c.view()));
        let copy = without_attachment_text(c.view());
        let Message::Person { attachments, .. } = &copy.messages[0] else {
            panic!("a person message");
        };
        assert_eq!(attachments.len(), 3);
        assert!(matches!(&attachments[0], Attachment::Page { title, .. } if title == "Pricing"));
        assert!(
            matches!(&attachments[1], Attachment::Selection { excerpt, host, .. }
            if excerpt.is_empty() && host == "example.com")
        );
        // The live conversation keeps its text.
        let Message::Person { attachments, .. } = &c.view().messages[0] else {
            panic!("a person message");
        };
        assert!(
            matches!(&attachments[1], Attachment::Selection { excerpt, .. }
            if excerpt == "secret quoted words")
        );
        assert!(!has_mail(&without_attachment_text(&View {
            id: "c".into(),
            title: None,
            messages: Vec::new(),
            seq: 0,
        })));
    }
}
