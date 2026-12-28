//! The assistant's service: one conversation per Space, a tool-using model loop per
//! message, and every effect on a page (marks, steps, styles, new tabs)
//! admitted here against what was actually read. Whatever commits waits for
//! the person; everything stops on Stop, AI off or a closed conversation.
#![deny(clippy::print_stderr, clippy::print_stdout, clippy::dbg_macro)]

pub mod agent;
pub mod app_groups;
mod app_run;
pub mod app_tools;
mod fault;
pub mod permission;
pub mod port;
pub mod session_port;
pub mod undo;
pub use zephium_page_assist as core;
mod readout;
pub mod steps;
pub mod tools;
// Fork (T-959): whole-page translation through the Page model.
pub mod translate;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use tokio::sync::{oneshot, Notify};
use zephium_core::ids::ProfileId;
use zephium_core::ports::store::MAX_CHAT_TITLE_BYTES;
use zephium_core::work::model::WorkModelReasoning;
use zephium_ipc::page_assist::*;
use zephium_mcp::server::limits::AmountLimiter;
use zephium_page_assist::citations::CitationBook;
use zephium_page_assist::conversation::Conversation;
use zephium_page_assist::lookups::{Entry, Lookups};
use zephium_page_assist::outline::Outline;
use zephium_page_assist::page::{PageRead, PageTraits};
use zephium_page_assist::policy::{self, TabFacts as PolicyFacts};
use zephium_page_assist::{suggest, text};

use port::*;

const VERSION: u16 = 2;
/// Most styles one site keeps.
pub const MAX_SITE_STYLES: usize = 8;
/// Most validated CSS one site keeps across its styles, in bytes, so its
/// stored row stays inside a settings value.
pub const MAX_SITE_CSS_BYTES: usize = 48 * 1024;
/// Conversations kept in memory at once.
const MAX_LIVE: usize = 12;
/// Addresses a conversation may open, from its reads and the person's words.
const MAX_LINKS: usize = 4096;
/// Old-table conversations the history list shows.
const HISTORY: u32 = zephium_core::ports::store::MAX_CHATS as u32;
/// Session-store chats the history list shows.
const HISTORY_SESSIONS: u32 = 1000;
/// Picked elements one tab keeps attached.
const MAX_PICKS: usize = 3;
/// Characters of a title the person types for a saved conversation.
const MAX_OWN_TITLE_CHARS: usize = 60;
/// Conversations a profile may keep pinned.
const MAX_PINNED: usize = 10;

/// The ports the service works through.
#[derive(Clone)]
pub struct Ports {
    /// Live tabs.
    pub page: Arc<dyn PagePort>,
    /// The Space's tab list and new tabs.
    pub tabs: Arc<dyn Tabs>,
    /// The person's Page model.
    pub models: Arc<dyn ModelSource>,
    /// The panel's event channel.
    pub events: Arc<dyn EventSink>,
    /// Time.
    pub clock: Arc<dyn Clock>,
    /// The shell's switches.
    pub settings: Arc<dyn Settings>,
    /// Starts Work.
    pub work: Arc<dyn WorkHandoff>,
    /// Page-style persistence.
    pub styles: Arc<dyn StyleStore>,
    /// Conversation persistence.
    pub conversations: Arc<dyn ConversationStore>,
    /// App, model, pin and own title of conversations.
    pub chat_meta: Arc<dyn ChatMeta>,
    /// Mail text for the AI, built in Rust.
    pub mail: Arc<dyn MailPort>,
    /// The app's log.
    pub diagnostics: Arc<dyn Diagnostics>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CancelReason {
    Stopped,
    Gone,
}

#[derive(Default)]
struct Cancel {
    reason: Mutex<Option<CancelReason>>,
    notify: Notify,
}

impl Cancel {
    fn cancel(&self, reason: CancelReason) {
        let mut slot = self.reason.lock().unwrap_or_else(|p| p.into_inner());
        if slot.is_none() {
            *slot = Some(reason);
        }
        drop(slot);
        self.notify.notify_waiters();
    }

    fn reason(&self) -> Option<CancelReason> {
        *self.reason.lock().unwrap_or_else(|p| p.into_inner())
    }

    async fn cancelled(&self) -> CancelReason {
        loop {
            let notified = self.notify.notified();
            if let Some(reason) = self.reason() {
                return reason;
            }
            notified.await;
        }
    }
}

type DecisionSender = oneshot::Sender<PageAssistDecisionV1>;

struct Running {
    reply: u32,
    cancel: Arc<Cancel>,
    /// A step's confirm, by its block.
    decision: Option<(u16, DecisionSender)>,
    resume: Option<oneshot::Sender<()>>,
    /// Steps are running: human input in their tab pauses them.
    leased: Arc<AtomicBool>,
    took_over: Arc<AtomicBool>,
    acting: Option<String>,
}

/// One page read in a reply, under its letters.
#[derive(Clone)]
struct ReadRecord {
    tab: String,
    epoch: u64,
    readout: Readout,
    page: PageRead,
}

struct PendingStyle {
    profile: ProfileId,
    site: String,
    summary: String,
    css: String,
    rules: u16,
}

#[derive(Default)]
struct ReplyData {
    book: CitationBook,
    reads: Vec<ReadRecord>,
    /// Tab/site pairs disclosed directly or inherited through conversation history.
    read_sites: std::collections::BTreeSet<(String, String)>,
    /// Replayed history whose source sites are no longer available in memory.
    unknown_read_sites: bool,
    /// `t1`, `t2`… in the order the reply met the tabs.
    handles: Vec<String>,
    outlines: HashMap<usize, Outline>,
    styles: HashMap<u16, PendingStyle>,
    handoffs: HashMap<u16, WorkStart>,
    /// The tab the reply works in: the attached page, then wherever go_to went.
    working: Option<String>,
}

struct Live {
    profile: ProfileId,
    conversation: Conversation,
    replies: HashMap<u32, ReplyData>,
    links: HashSet<String>,
    touched: u64,
    /// App and model id of the last reply that started, when known.
    model: Option<(String, String)>,
    /// Mail was attached at some point. Sticky until the conversation goes:
    /// every later turn runs without tools, because anything the mail said
    /// is untrusted and must not reach a tool through a follow-up question.
    /// Memory only; a conversation holding mail is never saved.
    held_mail: bool,
    /// Areas whose on-demand tools `more_tools` loaded. Memory only.
    tool_areas: HashSet<app_groups::Area>,
    /// How many messages, counted from the start of the chat, the session
    /// store already holds. A new chat starts at 0.
    saved: u32,
    /// The last save of this chat was refused or got no answer, so the store
    /// may hold an older copy of messages it already counts (a reply that grew
    /// after it was first saved). Memory only; cleared by the next save that
    /// succeeds, and tried again when the history is read.
    dirty: bool,
    /// The chat's stored permission mode (`always_ask` or `always_allow`), as
    /// last read from the session store.
    permission: Option<String>,
    /// The chat's latest compaction checkpoint.
    checkpoint: Option<zephium_page_assist::context::Checkpoint>,
    /// The chat was opened from the old `chats` table and its row there has not
    /// been removed yet: the first save that succeeds moves it over.
    legacy: bool,
    /// The mode is in the session store (a new chat's is stored with its first
    /// save).
    permission_stored: bool,
    /// A tool returned Mail text in this chat at some point (the taint). Sticky
    /// for the life of the chat and rebuilt after a reload.
    mail_read: bool,
    /// Sources of personal data the person allowed in this chat.
    sources: HashSet<app_tools::Source>,
    /// Input tokens of the latest model call, when one ran.
    last_input_tokens: Option<u32>,
    /// A compaction is running.
    compacting: bool,
    /// Current session lifecycle state, owned by Rust.
    session_state: AssistSessionStateV1,
    /// In-memory bounded queue of pending messages (at most `PAGE_ASSIST_MAX_QUEUE`).
    queue: SessionQueue,
    /// Bounded in-memory undo stack for reversible Change tools.
    undo: undo::UndoStack,
    /// The call each undo record belongs to: its reply, tool and arguments.
    undo_calls: HashMap<String, (u32, String, String)>,
    /// What the AI's tools found and changed in this chat. Memory only: never
    /// saved, gone with the chat and after a restart. It allows nothing.
    lookups: Lookups,
    /// The tab that was in front when the panel last asked for this chat.
    front: Option<String>,
}

/// The most mails that go out without a question within `AUTO_SEND_WINDOW`.
const MAX_AUTO_SENDS: usize = 5;
const AUTO_SEND_WINDOW: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// In-memory bounded message queue (at most `PAGE_ASSIST_MAX_QUEUE` items).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SessionQueue {
    items: VecDeque<String>,
}

impl SessionQueue {
    /// Appends `text` if the queue has fewer than `PAGE_ASSIST_MAX_QUEUE` items.
    pub fn enqueue(&mut self, text: String) -> bool {
        if self.items.len() >= PAGE_ASSIST_MAX_QUEUE {
            return false;
        }
        self.items.push_back(text);
        true
    }

    /// Removes and returns the queued item at `index`, or `None` if out of bounds.
    pub fn remove(&mut self, index: usize) -> Option<String> {
        self.items.remove(index)
    }

    /// Pops the oldest queued item.
    pub fn pop_front(&mut self) -> Option<String> {
        self.items.pop_front()
    }

    /// Empties the queue.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Snapshot of queued items in FIFO order.
    pub fn items(&self) -> Vec<String> {
        self.items.iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Returns whether transitioning from `from` to `to` is valid under the Ask session lifecycle.
pub fn can_transition_session_state(from: AssistSessionStateV1, to: AssistSessionStateV1) -> bool {
    if from == to {
        return true;
    }
    match to {
        // `failed(reason)` and `stopped` are reachable from any state.
        AssistSessionStateV1::Failed { .. } | AssistSessionStateV1::Stopped => true,
        AssistSessionStateV1::Connecting => matches!(
            from,
            AssistSessionStateV1::Ready
                | AssistSessionStateV1::Failed { .. }
                | AssistSessionStateV1::Stopped
        ),
        AssistSessionStateV1::Ready => matches!(
            from,
            AssistSessionStateV1::Connecting
                | AssistSessionStateV1::Working
                | AssistSessionStateV1::Waiting
                | AssistSessionStateV1::Failed { .. }
                | AssistSessionStateV1::Stopped
        ),
        AssistSessionStateV1::Working => matches!(
            from,
            AssistSessionStateV1::Ready | AssistSessionStateV1::Waiting
        ),
        AssistSessionStateV1::Waiting => matches!(from, AssistSessionStateV1::Working),
    }
}

/// Applies a validated Ask session state transition, returning `None` if invalid.
pub fn transition_session_state(
    from: AssistSessionStateV1,
    to: AssistSessionStateV1,
) -> Option<AssistSessionStateV1> {
    can_transition_session_state(from, to).then_some(to)
}

impl Live {
    /// A chat with nothing stored yet and every state field at its strict value.
    fn fresh(profile: ProfileId, conversation: Conversation, touched: u64) -> Self {
        Self {
            profile,
            conversation,
            replies: HashMap::new(),
            links: HashSet::new(),
            touched,
            model: None,
            held_mail: false,
            tool_areas: HashSet::new(),
            saved: 0,
            dirty: false,
            permission: None,
            checkpoint: None,
            legacy: false,
            permission_stored: false,
            mail_read: false,
            sources: HashSet::new(),
            last_input_tokens: None,
            compacting: false,
            session_state: AssistSessionStateV1::Ready,
            queue: SessionQueue::default(),
            undo: undo::UndoStack::default(),
            undo_calls: HashMap::new(),
            lookups: Lookups::default(),
            front: None,
        }
    }

    /// Whether the chat holds messages the session store does not have yet and
    /// that a save would store (a chat made from Mail is never saved).
    fn unsaved(&self) -> bool {
        !self.conversation.is_empty()
            && (self.saved < self.conversation.total() || self.dirty)
            && !self.has_mail()
    }

    /// Whether Mail the person pointed at is, or ever was, in the chat.
    fn has_mail(&self) -> bool {
        self.held_mail || self.conversation.all_messages().any(message_has_mail)
    }
}

/// An estimate of the tokens the model would be sent again for `live`: the
/// checkpoint's summary, every message after it and what the tools found.
fn replay_tokens_of(live: &Live) -> u32 {
    use zephium_page_assist::context::estimate_tokens;
    let base = live.conversation.base();
    let skip = live.checkpoint.as_ref().map_or(0, |checkpoint| {
        usize::try_from(checkpoint.up_to.saturating_sub(base)).unwrap_or(usize::MAX)
    });
    let summary = live
        .checkpoint
        .as_ref()
        .map_or(0, |checkpoint| estimate_tokens(&checkpoint.summary));
    live.conversation
        .all_messages()
        .skip(skip)
        .map(|message| match message {
            PageAssistMessageV1::Person { text, .. } => estimate_tokens(text),
            PageAssistMessageV1::Reply { blocks, .. } => blocks
                .iter()
                .map(|block| match block {
                    PageAssistBlockV1::Text { text, .. } => estimate_tokens(text),
                    _ => 0,
                })
                .fold(0, u32::saturating_add),
        })
        .fold(summary, u32::saturating_add)
        .saturating_add(live.lookups.tokens())
}

/// Whether `message` is a reply that called a Mail tool.
fn message_called_mail_tool(message: &PageAssistMessageV1) -> bool {
    match message {
        PageAssistMessageV1::Reply { blocks, .. } => blocks.iter().any(|block| {
            matches!(
                block,
                PageAssistBlockV1::Tool { tool } if tool.source == PageAssistToolSourceV1::Mail
            )
        }),
        PageAssistMessageV1::Person { .. } => false,
    }
}

/// Whether `message` carries a Mail attachment.
fn message_has_mail(message: &PageAssistMessageV1) -> bool {
    match message {
        PageAssistMessageV1::Person { attachments, .. } => attachments
            .iter()
            .any(|attachment| matches!(attachment, PageAssistAttachmentV1::Mail { .. })),
        PageAssistMessageV1::Reply { .. } => false,
    }
}

struct PickRecord {
    epoch: u64,
    label: String,
}

#[derive(Default)]
struct State {
    live: HashMap<String, Live>,
    /// Each Space's conversation in the panel.
    current: HashMap<String, String>,
    running: HashMap<String, Running>,
    /// The structure of each tab's latest read, for suggestions.
    traits: HashMap<String, (u64, PageTraits)>,
    /// Which items block owns each tab's marks.
    marks: HashMap<String, (String, u32, u16)>,
    picks: HashMap<(String, u64), PickRecord>,
    styles: HashMap<ProfileId, Vec<StoredStyle>>,
    /// Profiles whose saved site redesigns were sent to the engine since the
    /// last `end_all`; the engine keeps them in memory only.
    styles_restored: HashSet<ProfileId>,
    next_style: u64,
    next_conversation: u64,
    /// AI apps the person accepted the Mail notice for; memory only, so it
    /// resets with the app.
    mail_notice: HashSet<String>,
    /// Each profile's open chat tabs in order, shared by every Space of the
    /// profile. Read from the session store the first time a profile is seen.
    tabs: HashMap<ProfileId, Vec<OpenTab>>,
    /// The context window of each profile's Page model, as the model source
    /// last gave it (0: unknown). The one window every chat's compaction
    /// point and meter are measured against (T-797).
    windows: HashMap<ProfileId, u32>,
}

/// One chat of the strip as the service keeps it.
#[derive(Clone)]
struct OpenTab {
    id: String,
    /// The title last saved, for a chat that is not in memory.
    title: String,
    /// The permission mode last stored, for a chat that is not in memory.
    permission: Option<String>,
}

/// Replies one profile may run at once; a further ask is refused as Busy.
const MAX_RUNNING_PER_PROFILE: usize = 3;
/// Most chats one profile keeps open as tabs.
const MAX_TABS: usize = PAGE_ASSIST_MAX_TABS;

struct Shared {
    state: Mutex<State>,
    ports: Ports,
    /// The chat store, set once after construction; `NoSessions` until then.
    sessions: OnceLock<Arc<dyn session_port::SessionStore>>,
    /// The app tools, set once after construction; none until then.
    app_tools: OnceLock<Arc<dyn app_tools::AppTools>>,
    /// What each chat changed in the last hour. Memory only.
    amounts: AmountLimiter,
    /// When each mail of the last hour went out without a question.
    auto_sends: Mutex<VecDeque<Instant>>,
}

/// The assistant's service.
#[derive(Clone)]
pub struct PageAssist {
    shared: Arc<Shared>,
}

/// A reply's work, for the caller to spawn on its runtime.
pub type TurnTask = port::BoxFuture<'static, ()>;

fn site_of(url: Option<&str>) -> Option<String> {
    url.and_then(zephium_app::work_sites::site_of)
}

fn host_of(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once(':').map_or(host, |(host, port)| {
        if port.bytes().all(|b| b.is_ascii_digit()) {
            host
        } else {
            rest
        }
    });
    host.strip_prefix("www.")
        .unwrap_or(host)
        .to_ascii_lowercase()
}

fn effort_name(effort: WorkModelReasoning) -> &'static str {
    match effort {
        WorkModelReasoning::Low => "low",
        WorkModelReasoning::Medium => "medium",
        WorkModelReasoning::High => "high",
        WorkModelReasoning::XHigh => "xhigh",
        WorkModelReasoning::Max => "max",
    }
}

/// Web addresses the person wrote.
fn written_links(words: &str) -> impl Iterator<Item = String> + '_ {
    words
        .split_whitespace()
        .map(|word| {
            word.trim_start_matches(['(', '<', '"', '\''])
                .trim_end_matches(['.', ',', ';', ':', ')', '>', '"', '\'', '!', '?'])
        })
        .filter(|word| word.starts_with("http://") || word.starts_with("https://"))
        .filter(|word| policy::is_web_url(word) && word.len() <= 2048)
        .map(str::to_owned)
}

enum Admitted {
    /// Mail text Rust built, under a label from its first line.
    Mail {
        label: String,
        text: String,
    },
    Page {
        tab: String,
    },
    Selection {
        tab: String,
        site: String,
        text: String,
    },
    Element {
        tab: String,
        site: String,
        host: String,
        label: String,
        pick: Pick,
    },
}

impl PageAssist {
    /// A service over `ports`.
    pub fn new(ports: Ports) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                ports,
                sessions: OnceLock::new(),
                app_tools: OnceLock::new(),
                amounts: AmountLimiter::new(),
                auto_sends: Mutex::default(),
            }),
        }
    }

    /// Gives the service its chat store. The first store set is kept; a later
    /// call changes nothing.
    pub fn set_sessions(&self, store: Arc<dyn session_port::SessionStore>) {
        // A second store is dropped on purpose: the first one wins.
        let _ = self.shared.sessions.set(store);
    }

    /// The chat store: the one set with [`PageAssist::set_sessions`], or
    /// [`session_port::NoSessions`] when none was set.
    pub fn sessions(&self) -> Arc<dyn session_port::SessionStore> {
        match self.shared.sessions.get() {
            Some(store) => Arc::clone(store),
            None => Arc::new(session_port::NoSessions),
        }
    }

    /// Gives the service the app tools. The first set is kept; a later call
    /// changes nothing.
    pub fn set_app_tools(&self, tools: Arc<dyn app_tools::AppTools>) {
        // A second set is dropped on purpose: the first one wins.
        let _ = self.shared.app_tools.set(tools);
    }

    /// The app tools: the ones set with [`PageAssist::set_app_tools`], or
    /// [`app_tools::NoAppTools`] when none were set.
    pub fn app_tools(&self) -> Arc<dyn app_tools::AppTools> {
        match self.shared.app_tools.get() {
            Some(tools) => Arc::clone(tools),
            None => Arc::new(app_tools::NoAppTools),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn ports(&self) -> &Ports {
        &self.shared.ports
    }

    fn emit_all(&self, events: impl IntoIterator<Item = PageAssistChangedV1>) {
        for event in events {
            self.ports().events.emit(event);
        }
    }

    /// Folds an event into `reply` of `conversation` and sends it.
    fn apply(&self, conversation: &str, reply: u32, kind: PageAssistEventV1) -> bool {
        // These change a tab's running or waiting mark.
        let marks_tab = matches!(
            kind,
            PageAssistEventV1::State { .. }
                | PageAssistEventV1::Done { .. }
                | PageAssistEventV1::Failed { .. }
                | PageAssistEventV1::Cancelled
        );
        let (event, profile) = {
            let mut state = self.state();
            match state.live.get_mut(conversation) {
                Some(live) => (live.conversation.apply(reply, kind), Some(live.profile)),
                None => (None, None),
            }
        };
        let sent = event.is_some();
        self.emit_all(event);
        if let (true, true, Some(profile)) = (marks_tab, sent, profile) {
            self.emit_tabs(profile);
        }
        sent
    }

    fn conversation_wide(
        &self,
        conversation: &Conversation,
        kind: PageAssistEventV1,
    ) -> PageAssistChangedV1 {
        PageAssistChangedV1 {
            space: conversation.space().to_owned(),
            conversation: conversation.id().to_owned(),
            reply: 0,
            seq: 0,
            kind,
        }
    }

    async fn availability(&self, facts: Option<&TabFacts>) -> PageAssistAvailabilityV1 {
        let Some(facts) = facts else {
            return PageAssistAvailabilityV1::Unavailable;
        };
        let site = site_of(facts.url.as_deref());
        let mut policy = PolicyFacts {
            ai_enabled: self.ports().settings.ai_enabled(&facts.profile),
            private: facts.private,
            url: facts.url.as_deref(),
            viewer: facts.viewer || site.is_none(),
            sensitive: site
                .as_deref()
                .is_some_and(zephium_app::work_sites::is_sensitive),
            loading: facts.loading,
            has_model: true,
            supported: self.ports().page.supported(),
        };
        if policy::availability(&policy) == PageAssistAvailabilityV1::Ready {
            policy.has_model = self.ports().models.entry(&facts.profile).await.is_some();
        }
        policy::availability(&policy)
    }

    fn new_id(&self) -> String {
        let mut state = self.state();
        state.next_conversation += 1;
        format!(
            "c{:x}-{:x}",
            self.ports().clock.unix_ms(),
            state.next_conversation
        )
    }

    /// Keeps at most [`MAX_LIVE`] conversations in memory: the least recently
    /// used that is neither shown nor running leaves first. A chat that is not
    /// saved yet is saved before it leaves, so no message is lost to eviction.
    fn evict(&self) {
        loop {
            let oldest = {
                let mut state = self.state();
                if state.live.len() <= MAX_LIVE {
                    return;
                }
                let shown: HashSet<&String> = state.current.values().collect();
                let Some(oldest) = state
                    .live
                    .iter()
                    .filter(|(id, _)| !shown.contains(id) && !state.running.contains_key(*id))
                    .min_by_key(|(_, live)| live.touched)
                    .map(|(id, _)| id.clone())
                else {
                    return;
                };
                if !state.live.get(&oldest).is_some_and(Live::unsaved) {
                    state.live.remove(&oldest);
                    continue;
                }
                oldest
            };
            // One attempt; a chat the store refuses still leaves memory, so the
            // number of live chats stays bounded.
            self.persist(&oldest);
            self.state().live.remove(&oldest);
        }
    }

    /// The Space's conversation, made empty when it has none.
    fn current(&self, space: &str, profile: ProfileId) -> String {
        let now = self.ports().clock.now_ms();
        let existing = {
            let mut state = self.state();
            let id = state.current.get(space).cloned();
            match id {
                Some(id)
                    if state
                        .live
                        .get(&id)
                        .is_some_and(|live| live.profile == profile) =>
                {
                    if let Some(live) = state.live.get_mut(&id) {
                        live.touched = now;
                    }
                    Some(id)
                }
                _ => None,
            }
        };
        if let Some(id) = existing {
            return id;
        }
        let id = self.new_id();
        let mut state = self.state();
        state.live.insert(
            id.clone(),
            Live {
                permission: Some(self.ports().settings.permission_default()),
                ..Live::fresh(
                    profile,
                    Conversation::new(id.clone(), space.to_owned()),
                    now,
                )
            },
        );
        state.current.insert(space.to_owned(), id.clone());
        drop(state);
        self.evict();
        id
    }

    fn profile_for(&self, space: &str, facts: Option<&TabFacts>) -> Option<ProfileId> {
        facts
            .map(|facts| facts.profile)
            .or_else(|| self.ports().tabs.profile(space))
    }

    /// Everything the panel shows for `space` with `tab` in front.
    pub async fn status(&self, space: &str, tab: Option<&str>) -> PageAssistStatusV1 {
        let facts = tab.and_then(|tab| self.ports().page.facts(tab));
        let availability = self.availability(facts.as_ref()).await;
        let profile = self.profile_for(space, facts.as_ref());
        let mut status = PageAssistStatusV1 {
            version: VERSION,
            space: space.to_owned(),
            tab: tab.map(str::to_owned),
            availability,
            page: None,
            model: None,
            suggestions: Vec::new(),
            selection: None,
            can_pick: false,
            styled: false,
            conversation: PageAssistConversationV1 {
                id: String::new(),
                title: None,
                messages: Vec::new(),
                seq: 0,
            },
        };
        let Some(profile) = profile else {
            return status;
        };
        if facts.as_ref().is_some_and(|facts| facts.private)
            || !self.ports().settings.ai_enabled(&profile)
        {
            return status;
        }
        let id = self.current(space, profile);
        if let Some(tab) = tab {
            if let Some(live) = self.state().live.get_mut(&id) {
                live.front = Some(tab.to_owned());
            }
        }
        if let Some(view) = self
            .state()
            .live
            .get(&id)
            .map(|live| live.conversation.view().clone())
        {
            status.conversation = view;
        }
        let choice = self.ports().models.entry(&profile).await;
        self.note_window(
            profile,
            choice
                .as_ref()
                .map_or(0, |choice| choice.entry.context_window),
        );
        status.model = choice.map(|choice| PageAssistModelV1 {
            id: choice.entry.id.clone(),
            name: choice.entry.display_name,
            effort: choice
                .effort
                .filter(|_| choice.entry.supports.reasoning)
                .map(|effort| effort_name(effort).to_owned()),
        });
        let (Some(tab), Some(facts), PageAssistAvailabilityV1::Ready) = (tab, facts, availability)
        else {
            return status;
        };
        let url = facts.url.clone().unwrap_or_default();
        let site = site_of(Some(&url));
        status.page = Some(PageAssistPageV1 {
            tab: tab.to_owned(),
            host: host_of(&url),
            title: text::bounded(
                &text::clean(facts.title.as_deref().unwrap_or_default()),
                120,
            ),
        });
        status.can_pick = true;
        if let Some(site) = &site {
            status.styled = self
                .styles_of(&facts.profile)
                .iter()
                .any(|style| style.enabled && &style.site == site);
        }
        let cached = self
            .state()
            .traits
            .get(tab)
            .filter(|(epoch, _)| *epoch == facts.epoch)
            .map(|(_, traits)| *traits);
        let traits = match cached {
            Some(traits) => Some(traits),
            None => match self.ports().page.read(tab, facts.epoch).await {
                Ok(readout) if readout.epoch == facts.epoch => {
                    let read = readout::page_read(
                        "a",
                        site.as_deref().unwrap_or_default(),
                        &host_of(&url),
                        &readout,
                        &zephium_agentic::contains_recognized_secret,
                    );
                    self.state()
                        .traits
                        .insert(tab.to_owned(), (facts.epoch, read.traits));
                    Some(read.traits)
                }
                _ => None,
            },
        };
        let room = site
            .as_deref()
            .is_some_and(|site| self.site_has_room(&facts.profile, site, 0));
        status.suggestions = suggest::suggestions(&traits.unwrap_or_default(), room);
        status.selection = self
            .ports()
            .page
            .selection(tab, facts.epoch)
            .await
            .map(|selection| text::bounded(&text::clean(&selection), PAGE_ASSIST_MAX_EXCERPT_CHARS))
            .filter(|selection| !selection.is_empty());
        status
    }

    async fn admit(
        &self,
        profile: ProfileId,
        attach: &PageAssistAttachV1,
    ) -> Result<(Admitted, PageAssistAttachmentV1), PageAssistFaultV1> {
        if let PageAssistAttachV1::Mail { scope, refs } = attach {
            return self.admit_mail(profile, *scope, refs).await;
        }
        let tab = match attach {
            PageAssistAttachV1::Page { tab }
            | PageAssistAttachV1::Element { tab, .. }
            | PageAssistAttachV1::Selection { tab } => tab.clone(),
            // Mail is admitted by its own path (T-447). Until it lands, nothing
            // reads mail through this service.
            PageAssistAttachV1::Mail { .. } => return Err(PageAssistFaultV1::Unavailable),
        };
        let facts = self
            .ports()
            .page
            .facts(&tab)
            .filter(|facts| facts.profile == profile)
            .ok_or(PageAssistFaultV1::Invalid)?;
        if let Some(fault) = policy::refusal(self.availability(Some(&facts)).await) {
            return Err(fault);
        }
        let url = facts.url.clone().unwrap_or_default();
        let host = host_of(&url);
        let title = text::bounded(
            &text::clean(facts.title.as_deref().unwrap_or_default()),
            120,
        );
        Ok(match attach {
            PageAssistAttachV1::Page { .. } => (
                Admitted::Page { tab: tab.clone() },
                PageAssistAttachmentV1::Page { tab, host, title },
            ),
            PageAssistAttachV1::Selection { .. } => {
                let text = self
                    .ports()
                    .page
                    .selection(&tab, facts.epoch)
                    .await
                    .filter(|selection| !selection.trim().is_empty())
                    .ok_or(PageAssistFaultV1::NoSelection)?;
                let excerpt = text::bounded(&text::clean(&text), PAGE_ASSIST_MAX_EXCERPT_CHARS);
                (
                    Admitted::Selection {
                        tab: tab.clone(),
                        site: site_of(Some(&url)).ok_or(PageAssistFaultV1::NotWeb)?,
                        text,
                    },
                    PageAssistAttachmentV1::Selection { tab, excerpt, host },
                )
            }
            PageAssistAttachV1::Element { pick, .. } => {
                let id: u64 = pick.parse().map_err(|_| PageAssistFaultV1::Invalid)?;
                let label = {
                    let state = self.state();
                    let record = state
                        .picks
                        .get(&(tab.clone(), id))
                        .filter(|record| record.epoch == facts.epoch)
                        .ok_or(PageAssistFaultV1::PageChanged)?;
                    record.label.clone()
                };
                let picked = self
                    .ports()
                    .page
                    .pick_read(&tab, facts.epoch, id)
                    .await
                    .ok_or(PageAssistFaultV1::PageChanged)?;
                (
                    Admitted::Element {
                        tab: tab.clone(),
                        site: site_of(Some(&url)).ok_or(PageAssistFaultV1::NotWeb)?,
                        host: host.clone(),
                        label: label.clone(),
                        pick: picked,
                    },
                    PageAssistAttachmentV1::Element {
                        tab,
                        pick: pick.clone(),
                        label,
                        host,
                    },
                )
            }
            PageAssistAttachV1::Mail { .. } => return Err(PageAssistFaultV1::Unavailable),
        })
    }

    /// Admits Mail the person pointed at. Order matters: bounds, then the AI
    /// and model, then the notice for that AI app, and only then does Rust
    /// read the mail. The shown attachment holds a count, never mail text.
    async fn admit_mail(
        &self,
        profile: ProfileId,
        scope: MailScopeV1,
        refs: &[MailRefV1],
    ) -> Result<(Admitted, PageAssistAttachmentV1), PageAssistFaultV1> {
        let fail = |fault| {
            self.ports()
                .diagnostics
                .note(format_args!("assist: mail_attach ok=false"));
            Err(fault)
        };
        if !mail_refs_ok(scope, refs) {
            return fail(PageAssistFaultV1::Invalid);
        }
        if !self.ports().settings.ai_enabled(&profile) {
            return fail(PageAssistFaultV1::AiOff);
        }
        let Some(choice) = self.ports().models.entry(&profile).await else {
            return fail(PageAssistFaultV1::NoModel);
        };
        let app = agent::model_app(choice.entry.model.provider);
        if !self.state().mail_notice.contains(&app) {
            return fail(PageAssistFaultV1::MailNoticeRequired);
        }
        let raw = match self.ports().mail.mail_text(scope, refs).await {
            Ok(raw) => raw,
            Err(MailRefusal::Private | MailRefusal::Disabled) => {
                return fail(PageAssistFaultV1::Unavailable)
            }
            Err(MailRefusal::NotFound | MailRefusal::Invalid) => {
                return fail(PageAssistFaultV1::Invalid)
            }
        };
        let text = clean_mail(&raw);
        if text.is_empty() {
            return fail(PageAssistFaultV1::Invalid);
        }
        let label = text::bounded(&text::clean(text.lines().next().unwrap_or_default()), 120);
        let size = match text.len() {
            0..=2047 => "small",
            2048..=12287 => "medium",
            _ => "large",
        };
        self.ports()
            .diagnostics
            .note(format_args!("assist: mail_attach ok=true size={size}"));
        let count = u32::try_from(refs.len()).unwrap_or(u32::MAX);
        Ok((
            Admitted::Mail { label, text },
            PageAssistAttachmentV1::Mail { scope, count },
        ))
    }

    /// The person said yes to sending mail to `app` for this session. An empty
    /// or over-long name is ignored. Only Rust holds this; it resets with the
    /// app.
    pub fn accept_mail_notice(&self, app: &str) {
        let notice = PageAssistMailNoticeV1 {
            app: app.to_owned(),
        };
        if notice.is_valid() {
            self.state().mail_notice.insert(notice.app);
        }
    }

    /// Admits a message. On success the person's message and the reply's
    /// start have been sent, and the returned task, once spawned, produces
    /// the rest.
    pub async fn ask(
        &self,
        request: PageAssistAskV1,
    ) -> Result<(u32, TurnTask), PageAssistFaultV1> {
        let words = text::clean(&request.text);
        if request.text.len() > PAGE_ASSIST_MAX_QUESTION_BYTES
            || (words.is_empty() && request.suggestion.is_none())
            || request.attachments.len() > PAGE_ASSIST_MAX_ATTACHMENTS
        {
            return Err(PageAssistFaultV1::Invalid);
        }
        let space = request.space.clone();
        let profile = {
            let state = self.state();
            state
                .current
                .get(&space)
                .filter(|id| **id == request.conversation)
                .and_then(|id| state.live.get(id))
                .map(|live| live.profile)
                .ok_or(PageAssistFaultV1::Invalid)?
        };
        if !self.ports().settings.ai_enabled(&profile) {
            return Err(PageAssistFaultV1::AiOff);
        }
        if self.running_count(profile) >= MAX_RUNNING_PER_PROFILE {
            return Err(PageAssistFaultV1::Busy);
        }
        if self.ports().models.entry(&profile).await.is_none() {
            return Err(PageAssistFaultV1::NoModel);
        }
        let mut admitted = Vec::new();
        let mut shown = Vec::new();
        for attach in &request.attachments {
            let (inner, view) = self.admit(profile, attach).await?;
            admitted.push(inner);
            shown.push(view);
        }
        let conversation = request.conversation.clone();
        let cancel = Arc::new(Cancel::default());
        let leased = Arc::new(AtomicBool::new(false));
        let took_over = Arc::new(AtomicBool::new(false));
        let title = request
            .suggestion
            .filter(|_| words.is_empty())
            .map(suggest::request_text);
        let (reply, events) = {
            let mut state = self.state();
            // The Space may have moved on while the model and attachments
            // were looked up.
            if state.current.get(&space) != Some(&conversation) {
                return Err(PageAssistFaultV1::Invalid);
            }
            if state.running.contains_key(&conversation) {
                return Err(PageAssistFaultV1::Busy);
            }
            let running_here = state
                .running
                .keys()
                .filter(|id| {
                    state
                        .live
                        .get(*id)
                        .is_some_and(|live| live.profile == profile)
                })
                .count();
            if running_here >= MAX_RUNNING_PER_PROFILE {
                return Err(PageAssistFaultV1::Busy);
            }
            let Some(live) = state.live.get_mut(&conversation) else {
                return Err(PageAssistFaultV1::Invalid);
            };
            for link in written_links(&request.text) {
                if live.links.len() < MAX_LINKS {
                    live.links.insert(link);
                }
            }
            if admitted
                .iter()
                .any(|attachment| matches!(attachment, Admitted::Mail { .. }))
            {
                live.held_mail = true;
            }
            let mut events = live
                .conversation
                .say(&words, request.suggestion, shown, title);
            let (reply, started) = live.conversation.begin_reply();
            events.push(started);
            live.replies.insert(reply, ReplyData::default());
            state.running.insert(
                conversation.clone(),
                Running {
                    reply,
                    cancel: cancel.clone(),
                    decision: None,
                    resume: None,
                    leased: leased.clone(),
                    took_over: took_over.clone(),
                    acting: None,
                },
            );
            (reply, events)
        };
        self.emit_all(events);
        // Saved as soon as it has a message, so it is a tab at once.
        self.persist(&conversation);
        for attachment in &admitted {
            if let Admitted::Element { tab, pick, .. } = attachment {
                self.ports().page.pick_clear(tab, pick.pick);
                self.state().picks.remove(&(tab.clone(), pick.pick));
            }
        }
        let context = agent::Reply {
            service: self.clone(),
            conversation,
            space,
            profile,
            reply,
            words,
            suggestion: request.suggestion,
            attachments: admitted,
            cancel,
            leased,
            took_over,
            glowing: Mutex::new(Vec::new()),
        };
        Ok((reply, Box::pin(agent::run(context))))
    }

    /// How many replies of `profile` are running.
    fn running_count(&self, profile: ProfileId) -> usize {
        let state = self.state();
        state
            .running
            .keys()
            .filter(|id| {
                state
                    .live
                    .get(*id)
                    .is_some_and(|live| live.profile == profile)
            })
            .count()
    }

    fn running_reply<T>(
        &self,
        conversation: &str,
        reply: u32,
        apply: impl FnOnce(&mut Running) -> T,
    ) -> Option<T> {
        let mut state = self.state();
        let running = state
            .running
            .get_mut(conversation)
            .filter(|running| running.reply == reply)?;
        Some(apply(running))
    }

    /// Stops the Space's running reply.
    pub fn stop(&self, space: &str) -> bool {
        let state = self.state();
        let Some(running) = state
            .current
            .get(space)
            .and_then(|id| state.running.get(id))
        else {
            return false;
        };
        running.cancel.cancel(CancelReason::Stopped);
        true
    }

    /// Brings cite `n` of a reply into view on its page, while that page is
    /// the document the reply read.
    pub fn cite(&self, conversation: &str, reply: u32, n: u8) -> bool {
        let jump = {
            let state = self.state();
            let Some(data) = state
                .live
                .get(conversation)
                .and_then(|live| live.replies.get(&reply))
            else {
                return false;
            };
            data.book
                .jump(n)
                .map(|jump| (jump.tab.to_owned(), jump.epoch, jump.highlight.to_owned()))
        };
        let Some((tab, epoch, highlight)) = jump else {
            return false;
        };
        self.ports()
            .page
            .facts(&tab)
            .is_some_and(|facts| facts.epoch == epoch)
            && self.ports().page.highlight(&tab, epoch, &highlight)
    }

    /// Emphasises item `n` of an items block on its page; none clears it.
    pub fn focus(&self, conversation: &str, reply: u32, block: u16, n: Option<u8>) -> bool {
        let owner = {
            let state = self.state();
            state
                .marks
                .iter()
                .find(|(_, (c, r, b))| c == conversation && *r == reply && *b == block)
                .map(|(tab, _)| tab.clone())
        };
        let Some(tab) = owner else {
            return false;
        };
        let Some(facts) = self.ports().page.facts(&tab) else {
            return false;
        };
        self.ports()
            .page
            .mark_focus(&tab, facts.epoch, n, n.is_some());
        true
    }

    /// The person's answer to a waiting confirm, a proposed style or an
    /// offered handoff.
    pub fn decide(
        &self,
        conversation: &str,
        reply: u32,
        block: u16,
        decision: PageAssistDecisionV1,
    ) -> bool {
        let style = {
            let mut state = self.state();
            state
                .live
                .get_mut(conversation)
                .and_then(|live| live.replies.get_mut(&reply))
                .and_then(|data| data.styles.remove(&block))
        };
        if let Some(style) = style {
            let state = match decision {
                PageAssistDecisionV1::Approve => {
                    match self.add_style(&style.profile, &style.site, &style.summary, style.css) {
                        Some(id) => (PageStyleStateV1::Applied, Some(id)),
                        None => (PageStyleStateV1::Full, None),
                    }
                }
                PageAssistDecisionV1::Decline => (PageStyleStateV1::Declined, None),
            };
            let value = PageAssistBlockV1::Style {
                style: PageStyleProposalV1 {
                    id: state.1,
                    summary: style.summary,
                    site: style.site,
                    rules: style.rules,
                    state: state.0,
                },
            };
            self.apply(
                conversation,
                reply,
                PageAssistEventV1::Block { block, value },
            );
            self.persist(conversation);
            return true;
        }
        if decision == PageAssistDecisionV1::Decline
            && self.dismiss_handoff(conversation, reply, block)
        {
            return true;
        }
        self.running_reply(conversation, reply, |running| {
            match running.decision.take() {
                Some((at, sender)) if at == block => Some(sender),
                other => {
                    running.decision = other;
                    None
                }
            }
        })
        .flatten()
        .is_some_and(|sender| sender.send(decision).is_ok())
    }

    fn handoff_block(
        &self,
        conversation: &str,
        reply: u32,
        block: u16,
    ) -> Option<PageAssistHandoffV1> {
        let state = self.state();
        match state
            .live
            .get(conversation)?
            .conversation
            .blocks(reply)?
            .get(usize::from(block))?
        {
            PageAssistBlockV1::Handoff { handoff } => Some(handoff.clone()),
            _ => None,
        }
    }

    fn set_handoff(
        &self,
        conversation: &str,
        reply: u32,
        block: u16,
        state: PageAssistHandoffStateV1,
    ) {
        if let Some(mut handoff) = self.handoff_block(conversation, reply, block) {
            handoff.state = state;
            self.apply(
                conversation,
                reply,
                PageAssistEventV1::Block {
                    block,
                    value: PageAssistBlockV1::Handoff { handoff },
                },
            );
            self.persist(conversation);
        }
    }

    fn dismiss_handoff(&self, conversation: &str, reply: u32, block: u16) -> bool {
        let start = {
            let mut state = self.state();
            state
                .live
                .get_mut(conversation)
                .and_then(|live| live.replies.get_mut(&reply))
                .and_then(|data| data.handoffs.remove(&block))
        };
        if start.is_none() {
            return false;
        }
        self.set_handoff(
            conversation,
            reply,
            block,
            PageAssistHandoffStateV1::Dismissed,
        );
        true
    }

    /// Starts the Work a reply offered.
    pub async fn continue_work(
        &self,
        conversation: &str,
        reply: u32,
        block: u16,
    ) -> PageAssistContinueV1 {
        let failed = |fault| PageAssistContinueV1 {
            work: None,
            fault: Some(fault),
        };
        let taken = {
            let mut state = self.state();
            state.live.get_mut(conversation).and_then(|live| {
                let start = live.replies.get_mut(&reply)?.handoffs.remove(&block)?;
                Some((live.profile, live.conversation.space().to_owned(), start))
            })
        };
        let Some((profile, space, start)) = taken else {
            return failed(PageAssistFaultV1::Invalid);
        };
        if !self.ports().settings.ai_enabled(&profile) {
            return failed(PageAssistFaultV1::AiOff);
        }
        self.set_handoff(
            conversation,
            reply,
            block,
            PageAssistHandoffStateV1::Starting,
        );
        match self.ports().work.begin(&profile, &space, start).await {
            Some(work) => {
                self.set_handoff(
                    conversation,
                    reply,
                    block,
                    PageAssistHandoffStateV1::Started { work: work.clone() },
                );
                PageAssistContinueV1 {
                    work: Some(work),
                    fault: None,
                }
            }
            None => {
                let fault = PageAssistFaultV1::Unavailable;
                self.set_handoff(
                    conversation,
                    reply,
                    block,
                    PageAssistHandoffStateV1::Failed { fault },
                );
                failed(fault)
            }
        }
    }

    /// Continues a paused reply; it reads the page again first.
    pub fn resume(&self, conversation: &str, reply: u32) -> bool {
        self.running_reply(conversation, reply, |running| running.resume.take())
            .flatten()
            .is_some_and(|sender| sender.send(()).is_ok())
    }

    fn release_marks(&self, conversation: &str) -> Vec<String> {
        let owned: Vec<(String, u32, u16)> = {
            let mut state = self.state();
            let tabs: Vec<String> = state
                .marks
                .iter()
                .filter(|(_, (c, _, _))| c == conversation)
                .map(|(tab, _)| tab.clone())
                .collect();
            tabs.iter()
                .filter_map(|tab| state.marks.remove(tab).map(|(_, r, b)| (tab.clone(), r, b)))
                .collect()
        };
        for (tab, reply, block) in &owned {
            self.ports().page.marks_clear(tab);
            self.unmark(conversation, *reply, *block);
        }
        owned.into_iter().map(|(tab, _, _)| tab).collect()
    }

    /// Shows an items block's cards as no longer marked on the page.
    fn unmark(&self, conversation: &str, reply: u32, block: u16) {
        let value = {
            let state = self.state();
            match state
                .live
                .get(conversation)
                .and_then(|live| live.conversation.blocks(reply))
                .and_then(|blocks| blocks.get(usize::from(block)))
            {
                Some(PageAssistBlockV1::Items { tab, items }) if items.iter().any(|i| i.marked) => {
                    Some(PageAssistBlockV1::Items {
                        tab: tab.clone(),
                        items: items
                            .iter()
                            .cloned()
                            .map(|item| PageAssistItemV1 {
                                marked: false,
                                ..item
                            })
                            .collect(),
                    })
                }
                _ => None,
            }
        };
        if let Some(value) = value {
            self.apply(
                conversation,
                reply,
                PageAssistEventV1::Block { block, value },
            );
        }
    }

    /// The panel closed for `space`: its picks leave the pages. A running
    /// reply goes on and keeps its marks; otherwise the marks leave too.
    pub fn close(&self, space: &str) {
        let current = self.state().current.get(space).cloned();
        if let Some(conversation) = current {
            let running = self.state().running.contains_key(&conversation);
            if !running {
                self.release_marks(&conversation);
            }
        }
        let picks: Vec<(String, u64)> = self.state().picks.keys().cloned().collect();
        let picks: Vec<(String, u64)> = picks
            .into_iter()
            .filter(|(tab, _)| {
                self.ports()
                    .page
                    .facts(tab)
                    .is_some_and(|facts| facts.space.as_deref() == Some(space))
            })
            .collect();
        for (tab, pick) in picks {
            self.state().picks.remove(&(tab.clone(), pick));
            self.ports().page.pick_cancel(&tab);
            self.ports().page.pick_clear(&tab, pick);
        }
    }

    fn leave(&self, space: &str) {
        let current = self.state().current.remove(space);
        if let Some(conversation) = current {
            if let Some(running) = self.state().running.remove(&conversation) {
                running.cancel.cancel(CancelReason::Gone);
            }
            self.release_marks(&conversation);
            self.persist(&conversation);
        }
    }

    /// Takes the chat out of `space`'s panel without ending it: it is saved,
    /// stays a tab and keeps running if it was answering.
    fn detach_from_space(&self, space: &str) {
        let current = self.state().current.remove(space);
        if let Some(conversation) = current {
            let (running, shown) = {
                let state = self.state();
                (
                    state.running.contains_key(&conversation),
                    state.current.values().any(|id| *id == conversation),
                )
            };
            if !running && !shown {
                self.release_marks(&conversation);
            }
            self.persist(&conversation);
        }
    }

    /// Starts a new conversation in `space`; the old one stays open as a tab
    /// and in history, and keeps running if it was answering. False when
    /// there is no chat to leave or 24 tabs are open already.
    pub fn new_conversation(&self, space: &str) -> bool {
        let shown = {
            let state = self.state();
            state
                .current
                .get(space)
                .and_then(|id| state.live.get(id))
                .map(|live| (live.profile, live.conversation.is_empty()))
        };
        let profile = match shown {
            Some((_, true)) => return true,
            Some((profile, false)) => profile,
            None => return false,
        };
        if self.open_tabs(profile).len() >= MAX_TABS {
            return false;
        }
        self.detach_from_space(space);
        true
    }

    /// The profile's open tabs, loaded from the session store the first time.
    fn open_tabs(&self, profile: ProfileId) -> Vec<OpenTab> {
        if !self.state().tabs.contains_key(&profile) {
            let list: Vec<OpenTab> = self
                .sessions()
                .list_open(&profile)
                .into_iter()
                .take(MAX_TABS)
                .map(|row| OpenTab {
                    id: row.id,
                    title: row.title,
                    permission: row.permission_mode,
                })
                .collect();
            self.state().tabs.entry(profile).or_insert(list);
        }
        self.state().tabs.get(&profile).cloned().unwrap_or_default()
    }

    /// Puts a saved chat in the strip, or refreshes its title there. At most
    /// 24 tabs; a chat past that stays usable but is not in the strip.
    fn add_tab(&self, profile: ProfileId, id: &str, title: &str) {
        let tabs = self.open_tabs(profile);
        if tabs.iter().any(|tab| tab.id == id) {
            if let Some(tab) = self
                .state()
                .tabs
                .get_mut(&profile)
                .and_then(|list| list.iter_mut().find(|tab| tab.id == id))
            {
                title.clone_into(&mut tab.title);
            }
            return;
        }
        if tabs.len() >= MAX_TABS || !self.sessions().set_tab(&profile, id, true) {
            self.ports()
                .diagnostics
                .note(format_args!("page assist: conversation not added as a tab"));
            return;
        }
        let permission = self
            .state()
            .live
            .get(id)
            .and_then(|live| live.permission.clone());
        self.state().tabs.entry(profile).or_default().push(OpenTab {
            id: id.to_owned(),
            title: title.to_owned(),
            permission,
        });
    }

    fn permission_of(mode: Option<&str>) -> PageAssistPermissionV1 {
        match mode.and_then(permission::Mode::from_name) {
            Some(permission::Mode::AlwaysAllow) => PageAssistPermissionV1::AlwaysAllow,
            _ => PageAssistPermissionV1::AlwaysAsk,
        }
    }

    /// The strip of `profile` as the panel shows it.
    fn tab_views(&self, profile: ProfileId) -> Vec<PageAssistTabV1> {
        let tabs = self.open_tabs(profile);
        let ids: Vec<String> = tabs.iter().map(|tab| tab.id.clone()).collect();
        let labels: HashMap<String, ChatLabel> = self
            .ports()
            .chat_meta
            .meta(&profile, &ids)
            .into_iter()
            .map(|label| (label.id.clone(), label))
            .collect();
        let state = self.state();
        tabs.into_iter()
            .map(|tab| {
                let live = state.live.get(&tab.id);
                let label = labels.get(&tab.id);
                let title = label
                    .map(|label| label.title.clone())
                    .filter(|title| !title.is_empty())
                    .or_else(|| live.and_then(|live| live.conversation.view().title.clone()))
                    .unwrap_or(tab.title);
                let running = state.running.get(&tab.id);
                PageAssistTabV1 {
                    running: running.is_some(),
                    waiting: running.is_some_and(|running| running.decision.is_some()),
                    pinned: label.is_some_and(|label| label.pinned),
                    permission: Self::permission_of(
                        live.and_then(|live| live.permission.as_deref())
                            .or(tab.permission.as_deref()),
                    ),
                    id: tab.id,
                    title,
                }
            })
            .collect()
    }

    /// Tells every Space of `profile` that the strip changed.
    fn emit_tabs(&self, profile: ProfileId) {
        let tabs = self.tab_views(profile);
        let events: Vec<PageAssistChangedV1> = {
            let state = self.state();
            state
                .current
                .iter()
                .filter_map(|(space, id)| {
                    let live = state.live.get(id).filter(|live| live.profile == profile)?;
                    Some(PageAssistChangedV1 {
                        space: space.clone(),
                        conversation: live.conversation.id().to_owned(),
                        reply: 0,
                        seq: 0,
                        kind: PageAssistEventV1::Tabs { tabs: tabs.clone() },
                    })
                })
                .collect()
        };
        self.emit_all(events);
    }

    /// The open chat tabs of the profile `space` belongs to, the Space's
    /// active chat, its permission mode and its context meter. Empty for a
    /// Space with no chat (a private tab never gets one). The Page model is
    /// read again first, so the meter is measured against the window of the
    /// model the next reply uses, even right after a model switch (T-797).
    pub async fn chats(&self, space: &str) -> PageAssistChatsV1 {
        let profile = {
            let state = self.state();
            state
                .current
                .get(space)
                .and_then(|id| state.live.get(id))
                .map(|live| live.profile)
        };
        let Some(profile) = profile else {
            return PageAssistChatsV1::default();
        };
        if !self.ports().settings.ai_enabled(&profile) {
            return PageAssistChatsV1::default();
        }
        self.refresh_window(profile).await;
        let shown = {
            let state = self.state();
            let window = state.windows.get(&profile).copied().unwrap_or(0);
            state
                .current
                .get(space)
                .and_then(|id| state.live.get(id).map(|live| (id.clone(), live)))
                .filter(|(_, live)| live.profile == profile)
                .map(|(id, live)| (id, live.permission.clone(), self.context_of(live, window)))
        };
        let Some((active, permission, context)) = shown else {
            return PageAssistChatsV1::default();
        };
        PageAssistChatsV1 {
            version: 1,
            tabs: self.tab_views(profile),
            active,
            permission: Self::permission_of(permission.as_deref()),
            context,
        }
    }

    /// The context meter of a chat: the last call's input tokens, or an
    /// estimate from its text before any call ran, measured against the
    /// compaction point of `window`, the window of its profile's Page model
    /// (0: unknown). Worked out on every read, so the point follows the model
    /// and the setting instead of keeping the value of an older call (T-797).
    fn context_of(&self, live: &Live, window: u32) -> PageAssistContextV1 {
        use zephium_page_assist::context::effective_limit;
        let limit = effective_limit(self.ports().settings.auto_compact_tokens(), window);
        let estimate = live.last_input_tokens.is_none();
        let used = live
            .last_input_tokens
            .unwrap_or_else(|| replay_tokens_of(live));
        PageAssistContextV1 {
            used_tokens: used,
            limit_tokens: limit,
            window_tokens: (window > 0).then_some(window),
            estimate,
            compacting: live.compacting,
            checkpoint: live.checkpoint.is_some(),
            tainted: live.mail_read,
        }
    }

    /// The input tokens of the chat's latest model call, when one ran.
    pub(crate) fn last_input_tokens(&self, conversation: &str) -> Option<u32> {
        self.state()
            .live
            .get(conversation)
            .and_then(|live| live.last_input_tokens)
    }

    /// An estimate of the tokens the chat's next call replays.
    pub(crate) fn replay_tokens(&self, conversation: &str) -> u32 {
        self.state()
            .live
            .get(conversation)
            .map_or(0, replay_tokens_of)
    }

    /// Marks a compaction as running or finished and tells the panel.
    pub(crate) fn set_compacting(&self, conversation: &str, compacting: bool) {
        if let Some(live) = self.state().live.get_mut(conversation) {
            live.compacting = compacting;
        }
        self.emit_context(conversation);
    }

    /// Keeps a new checkpoint: the meter restarts from an estimate of the
    /// shorter replay until the next call reports its own count.
    pub(crate) fn set_checkpoint(
        &self,
        conversation: &str,
        checkpoint: zephium_page_assist::context::Checkpoint,
    ) {
        if let Some(live) = self.state().live.get_mut(conversation) {
            live.checkpoint = Some(checkpoint);
            live.last_input_tokens = None;
        }
        self.emit_context(conversation);
    }

    /// Summarizes the older exchanges of the chat `id` into a checkpoint, on
    /// request. The transcript stays whole; a refusal or failure changes
    /// nothing. Refused while the chat is answering, with AI off, with no model
    /// and in a private window.
    pub async fn compact(&self, space: &str, id: &str) -> Result<(), PageAssistFaultV1> {
        let profile = self
            .ports()
            .tabs
            .profile(space)
            .ok_or(PageAssistFaultV1::Invalid)?;
        let private = self.ports().tabs.list(&profile, space).iter().any(|tab| {
            self.ports()
                .page
                .facts(&tab.id)
                .is_some_and(|facts| facts.private)
        });
        if private {
            return Err(PageAssistFaultV1::Private);
        }
        if !self.ports().settings.ai_enabled(&profile) {
            return Err(PageAssistFaultV1::AiOff);
        }
        if self.ports().models.entry(&profile).await.is_none() {
            return Err(PageAssistFaultV1::NoModel);
        }
        let in_space = {
            let state = self.state();
            state.current.get(space).map(String::as_str) == Some(id)
                && state
                    .live
                    .get(id)
                    .is_some_and(|live| live.profile == profile)
        };
        if !in_space && !self.open_tabs(profile).iter().any(|tab| tab.id == id) {
            return Err(PageAssistFaultV1::Invalid);
        }
        if !self.state().live.contains_key(id) {
            let live = self
                .load_chat(profile, id, space)
                .ok_or(PageAssistFaultV1::Invalid)?;
            self.state().live.entry(id.to_owned()).or_insert(live);
        }
        let model = self
            .ports()
            .models
            .resolve(&profile)
            .await
            .map_err(fault::model_fault)?;
        let cancel = Arc::new(Cancel::default());
        {
            let mut state = self.state();
            if state.running.contains_key(id) {
                return Err(PageAssistFaultV1::Busy);
            }
            if state
                .live
                .get(id)
                .is_none_or(|live| live.profile != profile)
            {
                return Err(PageAssistFaultV1::Invalid);
            }
            state.running.insert(
                id.to_owned(),
                Running {
                    reply: 0,
                    cancel: cancel.clone(),
                    decision: None,
                    resume: None,
                    leased: Arc::new(AtomicBool::new(false)),
                    took_over: Arc::new(AtomicBool::new(false)),
                    acting: None,
                },
            );
        }
        self.emit_tabs(profile);
        let result = agent::compact_core(self, id, &model, &cancel).await;
        {
            let mut state = self.state();
            if state
                .running
                .get(id)
                .is_some_and(|running| Arc::ptr_eq(&running.cancel, &cancel))
            {
                state.running.remove(id);
            }
        }
        self.emit_tabs(profile);
        result
    }

    /// Tells every Space showing `conversation` how full its context is.
    fn emit_context(&self, conversation: &str) {
        let events: Vec<PageAssistChangedV1> = {
            let state = self.state();
            let Some(live) = state.live.get(conversation) else {
                return;
            };
            let window = state.windows.get(&live.profile).copied().unwrap_or(0);
            let context = self.context_of(live, window);
            state
                .current
                .iter()
                .filter(|(_, shown)| shown.as_str() == conversation)
                .map(|(space, _)| PageAssistChangedV1 {
                    space: space.clone(),
                    conversation: conversation.to_owned(),
                    reply: 0,
                    seq: 0,
                    kind: PageAssistEventV1::Context { context },
                })
                .collect()
        };
        self.emit_all(events);
    }

    /// Remembers the input tokens of the latest model call of `conversation`
    /// and the window of the model that ran it, and tells the panel.
    pub fn note_context(&self, conversation: &str, input_tokens: u64, model_window: u32) {
        let profile = {
            let mut state = self.state();
            let Some(live) = state.live.get_mut(conversation) else {
                return;
            };
            live.last_input_tokens = Some(u32::try_from(input_tokens).unwrap_or(u32::MAX));
            live.profile
        };
        if !self.note_window(profile, model_window) {
            self.emit_context(conversation);
        }
    }

    /// Records `window`, the context window of `profile`'s Page model (0:
    /// unknown). When it changed, every chat of the profile tells the Spaces
    /// showing it its new compaction point, and true is returned.
    pub(crate) fn note_window(&self, profile: ProfileId, window: u32) -> bool {
        let chats: Vec<String> = {
            let mut state = self.state();
            if state.windows.insert(profile, window) == Some(window) {
                return false;
            }
            state
                .live
                .iter()
                .filter(|(_, live)| live.profile == profile)
                .map(|(id, _)| id.clone())
                .collect()
        };
        for id in chats {
            self.emit_context(&id);
        }
        true
    }

    /// Reads the window of `profile`'s Page model from the model source, the
    /// same catalog the model picker lists, and records it.
    async fn refresh_window(&self, profile: ProfileId) -> bool {
        let window = self
            .ports()
            .models
            .entry(&profile)
            .await
            .map_or(0, |choice| choice.entry.context_window);
        self.note_window(profile, window)
    }

    /// The person chose another model or changed what the catalog holds: the
    /// window of every profile with an open chat is read again, and each chat
    /// whose compaction point moved tells the panel at once (T-797).
    pub async fn models_changed(&self) {
        let profiles: HashSet<ProfileId> = self
            .state()
            .live
            .values()
            .map(|live| live.profile)
            .collect();
        for profile in profiles {
            self.refresh_window(profile).await;
        }
    }

    /// Sets the permission mode of a chat that is open in `space` or in its
    /// profile's strip. Only `always_ask` and `always_allow` are accepted; a
    /// failed save leaves the old mode. It counts for the next permission
    /// decision, including one of a running reply.
    pub fn set_permission(&self, space: &str, id: &str, mode: &str) -> bool {
        let Some(chosen) = permission::Mode::from_name(mode) else {
            return false;
        };
        let Some(profile) = self.ports().tabs.profile(space) else {
            return false;
        };
        let in_space = {
            let state = self.state();
            state.current.get(space).map(String::as_str) == Some(id)
                && state
                    .live
                    .get(id)
                    .is_some_and(|live| live.profile == profile)
        };
        let in_strip = self.open_tabs(profile).iter().any(|tab| tab.id == id);
        if !in_space && !in_strip {
            return false;
        }
        if !self.state().live.contains_key(id) {
            let Some(live) = self.load_chat(profile, id, space) else {
                return false;
            };
            self.state().live.entry(id.to_owned()).or_insert(live);
        }
        let (owned, saved) = {
            let state = self.state();
            match state.live.get(id) {
                Some(live) => (live.profile == profile, live.saved > 0),
                None => (false, false),
            }
        };
        if !owned {
            return false;
        }
        // A chat with no row yet keeps its mode in memory until its first save.
        if saved && !self.sessions().set_permission(&profile, id, chosen.name()) {
            return false;
        }
        if let Some(live) = self.state().live.get_mut(id) {
            live.permission = Some(chosen.name().to_owned());
            live.permission_stored = saved;
        }
        if let Some(tab) = self
            .state()
            .tabs
            .get_mut(&profile)
            .and_then(|list| list.iter_mut().find(|tab| tab.id == id))
        {
            tab.permission = Some(chosen.name().to_owned());
        }
        self.emit_tabs(profile);
        self.emit_context(id);
        true
    }

    /// Everything the permission decision reads for one call, taken from the
    /// live chat now. A chat that is not in memory gets the strict values.
    pub fn permission_inputs(
        &self,
        conversation: &str,
        source: app_tools::Source,
        risk: app_tools::Risk,
        is_mail_send: bool,
    ) -> permission::Inputs {
        let state = self.state();
        match state.live.get(conversation) {
            Some(live) => permission::Inputs {
                mode: live
                    .permission
                    .as_deref()
                    .and_then(permission::Mode::from_name)
                    .unwrap_or(permission::Mode::AlwaysAsk),
                source,
                risk,
                tainted: live.mail_read,
                source_allowed: live.sources.contains(&source),
                mail_notice_accepted: live
                    .model
                    .as_ref()
                    .is_some_and(|(app, _)| state.mail_notice.contains(app)),
                // Set by the call, which knows the sending account.
                auto_send_email: false,
                is_mail_send,
                over_limit: false,
            },
            None => permission::Inputs {
                mode: permission::Mode::AlwaysAsk,
                source,
                risk,
                tainted: true,
                source_allowed: false,
                mail_notice_accepted: false,
                auto_send_email: false,
                is_mail_send,
                over_limit: false,
            },
        }
    }

    /// Both send switches: the main one, and `account` in the list.
    pub(crate) fn may_auto_send(&self, account: &str) -> bool {
        let settings = &self.ports().settings;
        settings.auto_send_email()
            && settings
                .auto_send_accounts()
                .iter()
                .any(|allowed| allowed == account)
    }

    /// Counts one mail sent without a question at `now`; false, and nothing is
    /// counted, when the last hour already holds the most allowed. One count
    /// for all chats.
    pub(crate) fn reserve_auto_send(&self, now: Instant) -> bool {
        let mut sent = self
            .shared
            .auto_sends
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while sent
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= AUTO_SEND_WINDOW)
        {
            sent.pop_front();
        }
        if sent.len() >= MAX_AUTO_SENDS {
            return false;
        }
        sent.push_back(now);
        true
    }

    /// The amount limit, keyed by chat id.
    pub(crate) fn amounts(&self) -> &AmountLimiter {
        &self.shared.amounts
    }

    /// The AI app the chat's latest reply started with, when one did.
    pub(crate) fn chat_app(&self, conversation: &str) -> Option<String> {
        self.state()
            .live
            .get(conversation)
            .and_then(|live| live.model.as_ref().map(|(app, _)| app.clone()))
    }

    /// The person allowed reading `source` in this chat.
    pub fn allow_source(&self, conversation: &str, source: app_tools::Source) {
        if let Some(live) = self.state().live.get_mut(conversation) {
            live.sources.insert(source);
        }
    }

    /// A tool returned Mail text in this chat: from now on changes and sends
    /// ask, and the panel is told.
    pub fn note_mail_read(&self, conversation: &str) {
        if let Some(live) = self.state().live.get_mut(conversation) {
            live.mail_read = true;
        }
        self.emit_context(conversation);
    }

    /// Shows an open chat in `space`. The Space's previous chat stays open as
    /// a tab and keeps running. False for an id the profile does not have.
    pub fn select_tab(&self, space: &str, id: &str) -> bool {
        self.open(space, id)
    }

    /// Closes a chat's tab: its answer stops, it is saved, and it stays in
    /// History. Every Space that showed it moves to the neighbouring open chat
    /// or starts a fresh one. Closing never deletes. False when the chat is not
    /// an open tab.
    pub fn close_tab(&self, space: &str, id: &str) -> bool {
        let Some(profile) = self.ports().tabs.profile(space) else {
            return false;
        };
        let Some(position) = self.open_tabs(profile).iter().position(|tab| tab.id == id) else {
            return false;
        };
        if let Some(running) = self.state().running.remove(id) {
            running.cancel.cancel(CancelReason::Gone);
        }
        self.release_marks(id);
        self.persist(id);
        let (neighbour, spaces) = {
            let mut state = self.state();
            let list = state.tabs.entry(profile).or_default();
            list.retain(|tab| tab.id != id);
            let neighbour = list
                .get(position)
                .or_else(|| position.checked_sub(1).and_then(|before| list.get(before)))
                .map(|tab| tab.id.clone());
            let spaces: Vec<String> = state
                .current
                .iter()
                .filter(|(_, shown)| shown.as_str() == id)
                .map(|(space, _)| space.clone())
                .collect();
            for space in &spaces {
                state.current.remove(space);
            }
            state.live.remove(id);
            (neighbour, spaces)
        };
        // The row stays: only the tab closes.
        self.sessions().set_tab(&profile, id, false);
        if let Some(neighbour) = neighbour {
            for space in &spaces {
                self.open(space, &neighbour);
            }
        }
        self.emit_tabs(profile);
        true
    }

    /// Every saved chat of `profile`, newest first: the session store's
    /// chats, then the old-table chats the session store does not have yet.
    fn saved_chats(&self, profile: &ProfileId) -> Vec<StoredConversation> {
        let mut list: Vec<StoredConversation> = self
            .sessions()
            .list_history(profile, HISTORY_SESSIONS)
            .into_iter()
            .map(|row| StoredConversation {
                id: row.id,
                space: row.space,
                title: row.title,
                updated_ms: row.updated_ms,
            })
            .collect();
        let known: HashSet<String> = list.iter().map(|entry| entry.id.clone()).collect();
        list.extend(
            self.ports()
                .conversations
                .list(profile, HISTORY)
                .into_iter()
                .filter(|entry| !known.contains(&entry.id)),
        );
        list.sort_by_key(|entry| std::cmp::Reverse(entry.updated_ms));
        list
    }

    /// Tries again to save every chat of `profile` that the session store
    /// refused or did not answer for, so the history does not wait for the
    /// next message to show it. At most [`MAX_LIVE`] chats are in memory.
    fn flush_unsaved(&self, profile: &ProfileId) {
        let pending: Vec<String> = self
            .state()
            .live
            .iter()
            .filter(|(_, live)| live.profile == *profile && live.unsaved())
            .map(|(id, _)| id.clone())
            .collect();
        for id in pending {
            self.persist(&id);
        }
    }

    /// Chats of `profile` that are in memory with messages and that the store
    /// still does not hold after [`PageAssist::flush_unsaved`], newest first.
    /// They are listed so a refusing store never makes a chat vanish from the
    /// history while it is still usable. A chat made from Mail is never listed.
    fn unstored_chats(&self, profile: &ProfileId) -> Vec<StoredConversation> {
        let now = self.ports().clock.unix_ms();
        let state = self.state();
        let mut list: Vec<StoredConversation> = state
            .live
            .iter()
            .filter(|(_, live)| {
                live.profile == *profile && !live.conversation.is_empty() && !live.has_mail()
            })
            .map(|(id, live)| {
                let title = live.conversation.view().title.as_deref();
                StoredConversation {
                    id: id.clone(),
                    space: live.conversation.space().to_owned(),
                    title: stored_title(title.unwrap_or_default()),
                    updated_ms: now,
                }
            })
            .collect();
        list.sort_by(|a, b| a.id.cmp(&b.id));
        list
    }

    /// Past conversations of the profile `space` belongs to.
    pub fn history(&self, space: &str) -> PageAssistHistoryV1 {
        let conversations = self
            .ports()
            .tabs
            .profile(space)
            .map(|profile| {
                self.flush_unsaved(&profile);
                let mut unstored = self.unstored_chats(&profile);
                let saved = self.saved_chats(&profile);
                unstored.retain(|entry| !saved.iter().any(|known| known.id == entry.id));
                let stored: Vec<StoredConversation> = unstored.into_iter().chain(saved).collect();
                let ids: Vec<String> = stored.iter().map(|s| s.id.clone()).collect();
                let labels: HashMap<String, ChatLabel> = self
                    .ports()
                    .chat_meta
                    .meta(&profile, &ids)
                    .into_iter()
                    .map(|label| (label.id.clone(), label))
                    .collect();
                let mut list: Vec<PageAssistPastV1> = stored
                    .into_iter()
                    .map(|stored| {
                        let label = labels.get(&stored.id);
                        PageAssistPastV1 {
                            title: label
                                .map(|l| l.title.clone())
                                .filter(|t| !t.is_empty())
                                .unwrap_or(stored.title),
                            app: label.map(|l| l.app.clone()).unwrap_or_default(),
                            model: label.map(|l| l.model.clone()).unwrap_or_default(),
                            pinned: label.is_some_and(|l| l.pinned),
                            archived: label.is_some_and(|l| l.archived),
                            id: stored.id,
                            space: stored.space,
                            updated_ms: stored.updated_ms as f64,
                        }
                    })
                    .collect();
                // Stable: pinned first, newest first inside.
                list.sort_by_key(|past| !past.pinned);
                list
            })
            .unwrap_or_default();
        PageAssistHistoryV1 {
            version: VERSION,
            conversations,
        }
    }

    /// A chat read from the stores: the session store first, then the old
    /// `chats` table. `None` when neither has it or a stored message cannot be
    /// read (the chat then stays as it is and can still be deleted).
    fn load_chat(&self, profile: ProfileId, id: &str, space: &str) -> Option<Live> {
        if let Some(session) = self.sessions().load(&profile, id) {
            let messages = session
                .messages
                .iter()
                .map(|body| serde_json::from_str::<PageAssistMessageV1>(body).ok())
                .collect::<Option<Vec<_>>>()?;
            let view = PageAssistConversationV1 {
                id: id.to_owned(),
                title: Some(session.row.title.clone()).filter(|title| !title.is_empty()),
                messages: Vec::new(),
                seq: 0,
            };
            let conversation =
                Conversation::restore_all(view, messages, session.first_idx, space.to_owned());
            // The saved copy keeps the label-only Mail tool cards, so the taint
            // survives a restart.
            let mail_read = conversation.all_messages().any(message_called_mail_tool);
            let stored_mode = session
                .row
                .permission_mode
                .clone()
                .filter(|mode| permission::Mode::from_name(mode).is_some());
            return Some(Live {
                saved: session.row.message_count,
                permission_stored: stored_mode.is_some(),
                permission: stored_mode
                    .or_else(|| Some(self.ports().settings.permission_default())),
                checkpoint: session.checkpoint.map(|checkpoint| {
                    zephium_page_assist::context::Checkpoint {
                        up_to: checkpoint.up_to,
                        summary: checkpoint.summary,
                    }
                }),
                mail_read,
                ..Live::fresh(profile, conversation, 0)
            });
        }
        let view = self
            .ports()
            .conversations
            .load(&profile, id)
            .and_then(|body| serde_json::from_str::<PageAssistConversationV1>(&body).ok())
            .filter(|view| view.id == id)?;
        let conversation = Conversation::restore(view, space.to_owned());
        let mail_read = conversation.all_messages().any(message_called_mail_tool);
        Some(Live {
            legacy: true,
            mail_read,
            permission: Some(self.ports().settings.permission_default()),
            ..Live::fresh(profile, conversation, 0)
        })
    }

    /// Shows a past conversation in `space`.
    pub fn open(&self, space: &str, conversation: &str) -> bool {
        let Some(profile) = self.ports().tabs.profile(space) else {
            return false;
        };
        if self.state().current.get(space).map(String::as_str) == Some(conversation) {
            return true;
        }
        let loaded = self.state().live.contains_key(conversation);
        if !loaded {
            let Some(live) = self.load_chat(profile, conversation, space) else {
                return false;
            };
            self.state().live.insert(conversation.to_owned(), live);
        }
        self.detach_from_space(space);
        let mut state = self.state();
        if state
            .live
            .get(conversation)
            .is_none_or(|live| live.profile != profile)
        {
            return false;
        }
        state
            .current
            .insert(space.to_owned(), conversation.to_owned());
        if let Some(live) = state.live.get_mut(conversation) {
            live.touched = self.ports().clock.now_ms();
        }
        drop(state);
        // A chat opened again leaves the archive (T-792): an archived chat is
        // never an open tab.
        if self
            .ports()
            .chat_meta
            .meta(&profile, &[conversation.to_owned()])
            .first()
            .is_some_and(|label| label.archived)
        {
            self.ports()
                .chat_meta
                .archive(&profile, conversation, false);
        }
        // An old-table chat moves to the session store as it opens, so it can
        // be a tab; every other saved chat joins the strip.
        self.persist(conversation);
        let title = self
            .state()
            .live
            .get(conversation)
            .and_then(|live| live.conversation.view().title.clone())
            .unwrap_or_default();
        self.add_tab(profile, conversation, &stored_title(&title));
        self.evict();
        self.emit_tabs(profile);
        true
    }

    /// Deletes a conversation; when it is shown, the Space starts afresh.
    pub fn delete(&self, space: &str, conversation: &str) -> bool {
        let Some(profile) = self.ports().tabs.profile(space) else {
            return false;
        };
        if self.state().current.get(space).map(String::as_str) == Some(conversation) {
            self.leave(space);
        }
        if let Some(running) = self.state().running.remove(conversation) {
            running.cancel.cancel(CancelReason::Gone);
        }
        let from_memory = {
            let mut state = self.state();
            let held = state
                .live
                .remove(conversation)
                .is_some_and(|live| live.profile == profile && !live.conversation.is_empty());
            if let Some(list) = state.tabs.get_mut(&profile) {
                list.retain(|tab| tab.id != conversation);
            }
            held
        };
        let from_sessions = self.sessions().delete(&profile, conversation);
        let from_old_table = self.ports().conversations.delete(&profile, conversation);
        let deleted = from_sessions || from_old_table || from_memory;
        if deleted {
            self.amounts().forget(conversation);
            self.ports().chat_meta.forget(&profile, conversation);
            self.emit_tabs(profile);
        }
        deleted
    }

    /// Whether `conversation` ever held mail, so its turns run without tools.
    fn tool_areas(&self, conversation: &str) -> HashSet<app_groups::Area> {
        self.state()
            .live
            .get(conversation)
            .map(|live| live.tool_areas.clone())
            .unwrap_or_default()
    }

    fn load_tool_area(&self, conversation: &str, area: app_groups::Area) {
        if let Some(live) = self.state().live.get_mut(conversation) {
            live.tool_areas.insert(area);
        }
    }

    fn held_mail(&self, conversation: &str) -> bool {
        self.state()
            .live
            .get(conversation)
            .is_some_and(Live::has_mail)
    }

    /// Whether `conversation` is a saved conversation of `profile`. A private
    /// tab never saves one, so it can be neither renamed nor pinned.
    fn is_saved(&self, profile: &ProfileId, conversation: &str) -> bool {
        self.saved_chats(profile)
            .iter()
            .any(|stored| stored.id == conversation)
    }

    /// Gives a saved conversation the title the person typed: trimmed, 1 to
    /// 60 characters, no control characters. False when refused.
    pub fn rename(&self, space: &str, conversation: &str, title: &str) -> bool {
        let title = title.trim();
        let length = title.chars().count();
        if !(1..=MAX_OWN_TITLE_CHARS).contains(&length) || title.chars().any(char::is_control) {
            return false;
        }
        let Some(profile) = self.ports().tabs.profile(space) else {
            return false;
        };
        let renamed = self.is_saved(&profile, conversation)
            && self.ports().chat_meta.rename(&profile, conversation, title);
        if renamed {
            self.emit_tabs(profile);
        }
        renamed
    }

    /// Pins or unpins a saved conversation; at most 10 stay pinned. False
    /// when refused.
    pub fn pin(&self, space: &str, conversation: &str, pinned: bool) -> bool {
        let Some(profile) = self.ports().tabs.profile(space) else {
            return false;
        };
        let stored = self.saved_chats(&profile);
        if !stored.iter().any(|entry| entry.id == conversation) {
            return false;
        }
        if pinned {
            let ids: Vec<String> = stored.into_iter().map(|entry| entry.id).collect();
            let others = self
                .ports()
                .chat_meta
                .meta(&profile, &ids)
                .iter()
                .filter(|label| label.pinned && label.id != conversation)
                .count();
            if others >= MAX_PINNED {
                return false;
            }
        }
        let done = self.ports().chat_meta.pin(&profile, conversation, pinned);
        if done {
            self.emit_tabs(profile);
        }
        done
    }

    /// Archives or unarchives a saved conversation (T-792). Archiving closes
    /// it as closing its tab does: its answer stops, it is saved, and every
    /// Space that showed it moves to the neighbouring open chat or starts a
    /// fresh one. It stays in History, marked archived, until it is unarchived
    /// (or opened again) or deleted. The flag is stored first, so a refused
    /// write changes nothing. False when refused.
    pub fn archive(&self, space: &str, conversation: &str, archived: bool) -> bool {
        let Some(profile) = self.ports().tabs.profile(space) else {
            return false;
        };
        if !self.is_saved(&profile, conversation)
            || !self
                .ports()
                .chat_meta
                .archive(&profile, conversation, archived)
        {
            return false;
        }
        if archived {
            let open = self
                .open_tabs(profile)
                .iter()
                .any(|tab| tab.id == conversation);
            if open {
                self.close_tab(space, conversation);
            }
            // A chat shown past the strip's limit is not a tab; it leaves
            // every Space that shows it all the same.
            let showing: Vec<String> = self
                .state()
                .current
                .iter()
                .filter(|(_, shown)| shown.as_str() == conversation)
                .map(|(space, _)| space.clone())
                .collect();
            for space in &showing {
                self.leave(space);
            }
        }
        self.emit_tabs(profile);
        true
    }

    /// Remembers which app and model a reply of `conversation` started with.
    /// Records the model a reply of `conversation` starts with and its
    /// window, so the meter is measured against it before the first call ends.
    fn note_model(&self, conversation: &str, app: String, model: String, window: u32) {
        let profile = {
            let mut state = self.state();
            let Some(live) = state.live.get_mut(conversation) else {
                return;
            };
            live.model = Some((app, model));
            live.profile
        };
        self.note_window(profile, window);
    }

    /// Saves the messages of `conversation` that the session store does not
    /// hold yet, starting two before its end (the last saved reply may have
    /// changed since). Nothing made from Mail is saved, an empty chat is not
    /// saved, and a store that refuses leaves the chat whole in memory.
    fn persist(&self, conversation: &str) {
        let keep_text = self.ports().settings.keep_attachments();
        let job = {
            let state = self.state();
            let Some(live) = state.live.get(conversation) else {
                return;
            };
            let chat = &live.conversation;
            // Nothing made from mail is saved in chat history (T-492): the
            // person's words, the attachment and the answers all stay here.
            if chat.is_empty() || live.has_mail() {
                return;
            }
            let view = chat.view();
            // Never before the latest checkpoint: the store refuses a rewrite
            // of messages its summary stands for.
            let from = live
                .saved
                .saturating_sub(2)
                .max(chat.base())
                .max(
                    live.checkpoint
                        .as_ref()
                        .map_or(0, |checkpoint| checkpoint.up_to),
                )
                .min(live.saved);
            let skip = usize::try_from(from - chat.base()).unwrap_or(usize::MAX);
            let mut messages = Vec::new();
            for message in chat.all_messages().skip(skip) {
                match serde_json::to_string(&stored_message(view, message, keep_text)) {
                    Ok(body) => messages.push(body),
                    Err(_) => return,
                }
            }
            SaveJob {
                profile: live.profile,
                id: view.id.clone(),
                space: chat.space().to_owned(),
                title: stored_title(view.title.as_deref().unwrap_or_default()),
                from,
                messages,
                total: chat.total(),
                model: live.model.clone(),
                legacy: live.legacy,
                permission: live.permission.clone().filter(|_| !live.permission_stored),
            }
        };
        let saved = self.sessions().save(
            &job.profile,
            &job.id,
            &job.space,
            &job.title,
            job.from,
            &job.messages,
        );
        if saved != session_port::SaveResult::Saved {
            self.ports()
                .diagnostics
                .note(format_args!("page assist: conversation not stored"));
            // The chat stays whole in memory; reading the history tries again.
            if let Some(live) = self.state().live.get_mut(&job.id) {
                live.dirty = true;
            }
            return;
        }
        if let Some((app, model)) = &job.model {
            self.ports()
                .chat_meta
                .record(&job.profile, &job.id, app, model);
        }
        if job.legacy {
            // The old row is removed once, after the chat is safely in the new store.
            self.ports().conversations.delete(&job.profile, &job.id);
        }
        let permission_stored = job
            .permission
            .as_deref()
            .is_some_and(|mode| self.sessions().set_permission(&job.profile, &job.id, mode));
        if let Some(live) = self.state().live.get_mut(&job.id) {
            live.saved = live.saved.max(job.total);
            live.dirty = false;
            if job.legacy {
                live.legacy = false;
            }
            if permission_stored && live.permission.as_deref() == job.permission.as_deref() {
                live.permission_stored = true;
            }
        }
        self.add_tab(job.profile, &job.id, &job.title);
        self.emit_tabs(job.profile);
    }

    /// The person starts picking an element on `tab`.
    pub async fn pick(&self, space: &str, tab: &str) -> PageAssistPickResponseV1 {
        let failed = |fault| PageAssistPickResponseV1 {
            pick: None,
            fault: Some(fault),
        };
        let Some(facts) = self.ports().page.facts(tab) else {
            return failed(PageAssistFaultV1::Unavailable);
        };
        if facts.space.as_deref().is_some_and(|s| s != space) {
            return failed(PageAssistFaultV1::Invalid);
        }
        if let Some(fault) = policy::refusal(self.availability(Some(&facts)).await) {
            return failed(fault);
        }
        match self.ports().page.pick(tab, facts.epoch).await {
            Ok(pick) => {
                let host = host_of(facts.url.as_deref().unwrap_or_default());
                let label = text::bounded(&text::clean(&pick.label), 64);
                let label = if label.is_empty() {
                    "Section".to_owned()
                } else {
                    label
                };
                let dropped: Vec<u64> = {
                    let mut state = self.state();
                    state.picks.insert(
                        (tab.to_owned(), pick.pick),
                        PickRecord {
                            epoch: facts.epoch,
                            label: label.clone(),
                        },
                    );
                    let mut mine: Vec<u64> = state
                        .picks
                        .keys()
                        .filter(|(t, _)| t == tab)
                        .map(|(_, id)| *id)
                        .collect();
                    mine.sort_unstable();
                    let excess = mine.len().saturating_sub(MAX_PICKS);
                    let dropped: Vec<u64> = mine.into_iter().take(excess).collect();
                    for id in &dropped {
                        state.picks.remove(&(tab.to_owned(), *id));
                    }
                    dropped
                };
                for id in dropped {
                    self.ports().page.pick_clear(tab, id);
                }
                PageAssistPickResponseV1 {
                    pick: Some(PageAssistPickV1 {
                        tab: tab.to_owned(),
                        pick: pick.pick.to_string(),
                        label,
                        host,
                    }),
                    fault: None,
                }
            }
            Err(PickFailure::Cancelled) => PageAssistPickResponseV1 {
                pick: None,
                fault: None,
            },
            Err(PickFailure::PageChanged) => failed(PageAssistFaultV1::PageChanged),
            Err(PickFailure::Unavailable) => failed(PageAssistFaultV1::Unavailable),
        }
    }

    /// Ends a pick in progress.
    pub fn pick_cancel(&self, tab: &str) {
        self.ports().page.pick_cancel(tab);
    }

    /// Detaches a picked element.
    pub fn detach(&self, tab: &str, pick: &str) -> bool {
        let Ok(id) = pick.parse::<u64>() else {
            return false;
        };
        let known = self.state().picks.remove(&(tab.to_owned(), id)).is_some();
        if known {
            self.ports().page.pick_clear(tab, id);
        }
        known
    }

    /// The tab committed a navigation: its marks and picks are gone, and
    /// replies that read it no longer jump to it.
    pub fn navigated(&self, tab: &str, _url: Option<&str>) {
        let (owner, inert) = {
            let mut state = self.state();
            state.traits.remove(tab);
            state.picks.retain(|(t, _), _| t != tab);
            let owner = state.marks.remove(tab);
            let inert: Vec<(String, u32)> = state
                .live
                .iter()
                .filter_map(|(id, live)| {
                    live.replies
                        .iter()
                        .filter(|(_, data)| data.reads.iter().any(|read| read.tab == tab))
                        .map(|(reply, _)| *reply)
                        .max()
                        .map(|reply| (id.clone(), reply))
                })
                .collect();
            (owner, inert)
        };
        if let Some((conversation, reply, block)) = owner {
            self.unmark(&conversation, reply, block);
        }
        for (conversation, reply) in inert {
            self.apply(&conversation, reply, PageAssistEventV1::Inert);
        }
    }

    /// The tab closed.
    pub fn tab_closed(&self, tab: &str) {
        let mut state = self.state();
        state.traits.remove(tab);
        state.picks.retain(|(t, _), _| t != tab);
        state.marks.remove(tab);
    }

    /// The person used the tab: steps running on it pause.
    pub fn human_input(&self, tab: &str) {
        let state = self.state();
        for running in state.running.values() {
            if running.acting.as_deref() == Some(tab) && running.leased.load(Ordering::Acquire) {
                running.took_over.store(true, Ordering::Release);
            }
        }
    }

    /// Ends every conversation in memory: AI off, profile switch or quit.
    pub fn end_all(&self) {
        let (events, tabs) = {
            let mut state = self.state();
            for running in state.running.values() {
                running.cancel.cancel(CancelReason::Gone);
            }
            state.running.clear();
            let events: Vec<PageAssistChangedV1> = state
                .current
                .values()
                .filter_map(|id| state.live.get(id))
                .map(|live| {
                    self.conversation_wide(&live.conversation, PageAssistEventV1::Invalidated)
                })
                .collect();
            let tabs: Vec<String> = state.marks.drain().map(|(tab, _)| tab).collect();
            state.picks.clear();
            state.current.clear();
            state.live.clear();
            state.traits.clear();
            state.styles_restored.clear();
            (events, tabs)
        };
        for tab in tabs {
            self.ports().page.marks_clear(&tab);
        }
        self.emit_all(events);
    }

    // ------------------------------------------------------------ page styles

    fn styles_of(&self, profile: &ProfileId) -> Vec<StoredStyle> {
        let mut state = self.state();
        if !state.styles.contains_key(profile) {
            let loaded = self.ports().styles.load(profile);
            state.styles.insert(*profile, loaded);
        }
        state.styles.get(profile).cloned().unwrap_or_default()
    }

    fn apply_site(&self, profile: &ProfileId, site: &str, styles: &[StoredStyle]) {
        let css: String = styles
            .iter()
            .filter(|style| style.enabled && style.site == site)
            .map(|style| style.css.as_str())
            .collect();
        self.ports().page.apply_styles(profile, site, &css);
    }

    /// Sends every enabled saved site redesign of `profile` to the engine,
    /// once per profile until `end_all`. The engine holds redesigns in memory
    /// only, so without this a site loads unstyled after a restart.
    pub fn restore_styles(&self, profile: &ProfileId) {
        if !self.state().styles_restored.insert(*profile) {
            return;
        }
        let styles = self.styles_of(profile);
        let mut sites: Vec<&str> = styles
            .iter()
            .filter(|style| style.enabled)
            .map(|style| style.site.as_str())
            .collect();
        sites.sort_unstable();
        sites.dedup();
        for site in &sites {
            self.apply_site(profile, site, &styles);
        }
        self.ports().diagnostics.note(format_args!(
            "page styles: restored {} site redesign(s)",
            sites.len()
        ));
    }

    fn change_styles(
        &self,
        profile: &ProfileId,
        site: &str,
        change: impl FnOnce(&mut Vec<StoredStyle>) -> bool,
    ) -> bool {
        let mut styles = self.styles_of(profile);
        if !change(&mut styles) || !self.ports().styles.save(profile, &styles) {
            return false;
        }
        self.apply_site(profile, site, &styles);
        self.state().styles.insert(*profile, styles);
        true
    }

    /// Whether `site` can take one more style of `bytes` CSS.
    pub(crate) fn site_has_room(&self, profile: &ProfileId, site: &str, bytes: usize) -> bool {
        let styles = self.styles_of(profile);
        let (count, size) = styles
            .iter()
            .filter(|style| style.site == site)
            .fold((0, 0), |(count, size), style| {
                (count + 1, size + style.css.len())
            });
        count < MAX_SITE_STYLES && size + bytes <= MAX_SITE_CSS_BYTES
    }

    /// Stores and applies a validated style; none when the site is full or
    /// it could not be stored.
    pub(crate) fn add_style(
        &self,
        profile: &ProfileId,
        site: &str,
        summary: &str,
        css: String,
    ) -> Option<String> {
        if !self.site_has_room(profile, site, css.len()) {
            return None;
        }
        let id = {
            let mut state = self.state();
            state.next_style += 1;
            format!("s{}-{}", self.ports().clock.now_ms(), state.next_style)
        };
        let style = StoredStyle {
            id: id.clone(),
            site: site.to_owned(),
            summary: summary.to_owned(),
            css,
            enabled: true,
        };
        self.change_styles(profile, site, |styles| {
            styles.push(style);
            true
        })
        .then_some(id)
    }

    fn site_styles(&self, profile: &ProfileId, site: &str) -> Vec<PageStyleV1> {
        self.styles_of(profile)
            .into_iter()
            .filter(|style| style.site == site)
            .map(|style| PageStyleV1 {
                id: style.id,
                summary: style.summary,
                enabled: style.enabled,
            })
            .collect()
    }

    fn tab_site(&self, tab: &str) -> Option<(ProfileId, String)> {
        let facts = self.ports().page.facts(tab)?;
        Some((facts.profile, site_of(facts.url.as_deref())?))
    }

    /// The styles of the site in `tab`.
    pub fn styles(&self, tab: &str) -> PageStylesV1 {
        let (site, styles) = match self.tab_site(tab) {
            Some((profile, site)) => {
                let styles = self.site_styles(&profile, &site);
                (Some(site), styles)
            }
            None => (None, Vec::new()),
        };
        PageStylesV1 {
            version: VERSION,
            tab: tab.to_owned(),
            site,
            styles,
        }
    }

    /// Turns one of the tab's site styles on or off.
    pub fn toggle_style(&self, tab: &str, style: &str, enabled: bool) -> PageStylesV1 {
        if let Some((profile, site)) = self.tab_site(tab) {
            self.set_style(&profile, &site, style, Some(enabled));
        }
        self.styles(tab)
    }

    /// Deletes one of the tab's site styles.
    pub fn remove_style(&self, tab: &str, style: &str) -> PageStylesV1 {
        if let Some((profile, site)) = self.tab_site(tab) {
            self.set_style(&profile, &site, style, None);
        }
        self.styles(tab)
    }

    /// Returns `(profile, site, enabled)` for a reserved style `id` on `tab`'s site.
    pub fn tab_site_style(&self, tab: &str, id: &str) -> Option<(ProfileId, String, bool)> {
        let (profile, site) = self.tab_site(tab)?;
        let enabled = self
            .styles_of(&profile)
            .iter()
            .any(|style| style.site == site && style.id == id && style.enabled);
        Some((profile, site, enabled))
    }

    /// Upserts (or removes when `css` is `None`) a reserved site style by `id`
    /// for `tab`'s site, validating through `zephium_page_assist::css`.
    pub fn upsert_reserved_style(
        &self,
        tab: &str,
        id: &str,
        summary: &str,
        css: Option<&str>,
    ) -> Option<(ProfileId, String)> {
        let (profile, site) = self.tab_site(tab)?;
        let validated = match css {
            Some(raw) => Some(zephium_page_assist::css::validate(raw).ok()?.css),
            None => None,
        };
        let _ = self.change_styles(&profile, &site, |styles| match validated {
            Some(css) => {
                if let Some(existing) = styles
                    .iter_mut()
                    .find(|style| style.id == id && style.site == site)
                {
                    existing.summary = summary.to_owned();
                    existing.css = css;
                    existing.enabled = true;
                } else {
                    styles.push(StoredStyle {
                        id: id.to_owned(),
                        site: site.clone(),
                        summary: summary.to_owned(),
                        css,
                        enabled: true,
                    });
                }
                true
            }
            None => {
                let before = styles.len();
                styles.retain(|style| !(style.id == id && style.site == site));
                styles.len() != before
            }
        });
        Some((profile, site))
    }

    fn set_style(&self, profile: &ProfileId, site: &str, id: &str, enabled: Option<bool>) -> bool {
        self.change_styles(profile, site, |styles| {
            let Some(index) = styles
                .iter()
                .position(|style| style.id == id && style.site == site)
            else {
                return false;
            };
            match enabled {
                Some(enabled) => styles[index].enabled = enabled,
                None => {
                    styles.remove(index);
                }
            }
            true
        })
    }

    /// Every site's styles in `profile`, for Settings.
    pub fn all_styles(&self, profile: &ProfileId) -> PageStylesAllV1 {
        let mut sites: Vec<PageSiteStylesV1> = Vec::new();
        for style in self.styles_of(profile) {
            let row = PageStyleV1 {
                id: style.id,
                summary: style.summary,
                enabled: style.enabled,
            };
            match sites.iter_mut().find(|site| site.site == style.site) {
                Some(site) => site.styles.push(row),
                None => sites.push(PageSiteStylesV1 {
                    site: style.site,
                    styles: vec![row],
                }),
            }
        }
        sites.sort_by(|a, b| a.site.cmp(&b.site));
        PageStylesAllV1 {
            version: VERSION,
            profile: profile.to_string(),
            sites,
        }
    }

    /// Turns a site's style on or off from Settings.
    pub fn toggle_style_for(
        &self,
        profile: &ProfileId,
        site: &str,
        style: &str,
        enabled: bool,
    ) -> PageStylesAllV1 {
        self.set_style(profile, site, style, Some(enabled));
        self.all_styles(profile)
    }

    /// Deletes a site's style from Settings.
    pub fn remove_style_for(
        &self,
        profile: &ProfileId,
        site: &str,
        style: &str,
    ) -> PageStylesAllV1 {
        self.set_style(profile, site, style, None);
        self.all_styles(profile)
    }

    /// The enabled styles of `site`, for a page that just loaded.
    pub fn site_css(&self, profile: &ProfileId, site: &str) -> String {
        self.styles_of(profile)
            .iter()
            .filter(|style| style.enabled && style.site == site)
            .map(|style| style.css.as_str())
            .collect()
    }
}

/// What one save writes.
struct SaveJob {
    profile: ProfileId,
    id: String,
    space: String,
    title: String,
    from: u32,
    messages: Vec<String>,
    total: u32,
    model: Option<(String, String)>,
    legacy: bool,
    /// A mode the session store does not hold yet.
    permission: Option<String>,
}

/// `message` in its stored form: a quoted selection loses its text unless the
/// person keeps attachments, and a reply that called a Mail tool keeps only its
/// label-only tool cards and the sentence saying the answer is not saved.
fn stored_message(
    view: &PageAssistConversationV1,
    message: &PageAssistMessageV1,
    keep_attachments: bool,
) -> PageAssistMessageV1 {
    use zephium_page_assist::conversation::{without_attachment_text, without_mail_tool_text};
    let mut one = PageAssistConversationV1 {
        id: view.id.clone(),
        title: None,
        messages: vec![message.clone()],
        seq: 0,
    };
    if !keep_attachments {
        one = without_attachment_text(&one);
    }
    one = without_mail_tool_text(&one);
    one.messages.pop().unwrap_or_else(|| message.clone())
}

/// Mail text for the prompt: each line cleaned of control and invisible
/// characters, blank lines kept, cut to the mail byte limit (the reader cuts
/// first; this is the second guard).
fn clean_mail(raw: &str) -> String {
    let mut out = String::new();
    for line in raw.lines() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&text::clean(line));
        if out.len() >= PAGE_ASSIST_MAX_MAIL_TEXT_BYTES {
            break;
        }
    }
    let mut end = out.len().min(PAGE_ASSIST_MAX_MAIL_TEXT_BYTES);
    while !out.is_char_boundary(end) {
        end -= 1;
    }
    out.truncate(end);
    out.trim().to_owned()
}

/// `title` cut to whole characters within the store's byte limit.
fn stored_title(title: &str) -> String {
    let mut end = title.len().min(MAX_CHAT_TITLE_BYTES);
    while !title.is_char_boundary(end) {
        end -= 1;
    }
    title[..end].to_owned()
}

impl PageAssist {
    /// Current session lifecycle state for `conversation` (defaults to `Ready` if not loaded).
    pub fn session_state(&self, conversation: &str) -> AssistSessionStateV1 {
        self.state()
            .live
            .get(conversation)
            .map_or(AssistSessionStateV1::Ready, |live| live.session_state)
    }

    /// Transitions `conversation` to `next` if valid, emitting `SessionState` to active spaces.
    pub fn set_session_state(&self, conversation: &str, next: AssistSessionStateV1) -> bool {
        let events: Vec<PageAssistChangedV1> = {
            let mut state = self.state();
            let Some(live) = state.live.get_mut(conversation) else {
                return false;
            };
            let Some(updated) = transition_session_state(live.session_state, next) else {
                return false;
            };
            live.session_state = updated;
            state
                .current
                .iter()
                .filter(|(_, id)| id.as_str() == conversation)
                .map(|(space, _)| PageAssistChangedV1 {
                    space: space.clone(),
                    conversation: conversation.to_owned(),
                    reply: 0,
                    seq: 0,
                    kind: PageAssistEventV1::SessionState { state: updated },
                })
                .collect()
        };
        self.emit_all(events);
        true
    }

    /// Queued messages for `conversation` in FIFO order.
    pub fn queued_messages(&self, conversation: &str) -> Vec<String> {
        self.state()
            .live
            .get(conversation)
            .map_or_else(Vec::new, |live| live.queue.items())
    }

    /// Enqueues `text` on `conversation` if under `PAGE_ASSIST_MAX_QUEUE`.
    pub fn enqueue_message(&self, conversation: &str, text: String) -> bool {
        let mut state = self.state();
        let Some(live) = state.live.get_mut(conversation) else {
            return false;
        };
        live.queue.enqueue(text)
    }

    /// Removes and returns the queued message at `index` for `conversation`.
    pub fn remove_queued_message(&self, conversation: &str, index: usize) -> Option<String> {
        let mut state = self.state();
        let live = state.live.get_mut(conversation)?;
        live.queue.remove(index)
    }

    /// Clears all queued messages for `conversation`.
    pub fn clear_queued_messages(&self, conversation: &str) {
        if let Some(live) = self.state().live.get_mut(conversation) {
            live.queue.clear();
        }
    }

    /// Global Stop: cancels every active run, empties all message queues, and
    /// transitions all loaded conversations to `Stopped`.
    pub fn global_stop(&self) {
        let events: Vec<PageAssistChangedV1> = {
            let mut state = self.state();
            for (_, running) in state.running.drain() {
                running.cancel.cancel(CancelReason::Stopped);
            }
            for live in state.live.values_mut() {
                live.queue.clear();
                live.session_state = AssistSessionStateV1::Stopped;
            }
            state
                .current
                .iter()
                .filter_map(|(space, id)| {
                    state.live.get(id).map(|_| PageAssistChangedV1 {
                        space: space.clone(),
                        conversation: id.clone(),
                        reply: 0,
                        seq: 0,
                        kind: PageAssistEventV1::SessionState {
                            state: AssistSessionStateV1::Stopped,
                        },
                    })
                })
                .collect()
        };
        self.emit_all(events);
    }

    /// The tab the person had in front of `conversation`.
    fn front_tab(&self, conversation: &str) -> Option<String> {
        self.state().live.get(conversation)?.front.clone()
    }

    /// The profile `conversation` belongs to.
    pub fn profile_of(&self, conversation: &str) -> Option<ProfileId> {
        Some(self.state().live.get(conversation)?.profile)
    }

    /// Records a reversible Change tool action on `conversation` and returns its undo id.
    pub fn record_undo(&self, conversation: &str, action: undo::UndoAction) -> Option<String> {
        let mut state = self.state();
        let live = state.live.get_mut(conversation)?;
        Some(live.undo.push(action))
    }

    /// Keeps a finished or stopped app tool call for the chat's later
    /// messages, with the undo record it made.
    fn remember(&self, conversation: &str, entry: Entry, stopped: bool, undo_id: Option<&str>) {
        let mut state = self.state();
        let Some(live) = state.live.get_mut(conversation) else {
            return;
        };
        if let Some(id) = undo_id {
            let undo = &live.undo;
            live.undo_calls.retain(|known, _| undo.can_undo(known));
            live.undo_calls.insert(
                id.to_owned(),
                (entry.reply, entry.tool.clone(), entry.args.clone()),
            );
        }
        if stopped {
            live.lookups.note_stopped(entry);
        } else {
            live.lookups.note(entry);
        }
    }

    /// What the tools found earlier in the chat, as far as `app` may read it.
    fn remembered(&self, conversation: &str, app: &str, now_ms: u64) -> Option<String> {
        self.state()
            .live
            .get(conversation)?
            .lookups
            .text_for(app, now_ms)
    }

    /// Drops what the tools found up to `reply`, which a summary now covers.
    fn forget_through(&self, conversation: &str, reply: u32) {
        if let Some(live) = self.state().live.get_mut(conversation) {
            live.lookups.forget_through(reply);
        }
    }

    /// Undoes a recorded Change tool action on `conversation` using `executor`, refusing unknown or double-undo ids.
    pub fn undo_change(
        &self,
        conversation: &str,
        undo_id: &str,
        executor: &dyn undo::UndoExecutor,
    ) -> Result<undo::UndoAction, undo::UndoError> {
        let action = {
            let mut state = self.state();
            let live = state
                .live
                .get_mut(conversation)
                .ok_or(undo::UndoError::Unknown)?;
            live.undo.take(undo_id)?
        };
        undo::apply_undo(&action, executor)?;
        if let Some(live) = self.state().live.get_mut(conversation) {
            if let Some((reply, tool, args)) = live.undo_calls.remove(undo_id) {
                live.lookups.mark_undone(reply, &tool, &args);
            }
        }
        Ok(action)
    }
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn session_state_transitions_enforce_lifecycle() {
        use AssistSessionFaultReasonV1 as R;
        use AssistSessionStateV1 as S;

        // Valid happy path: connecting -> ready -> working -> waiting -> working -> ready
        assert_eq!(
            transition_session_state(S::Ready, S::Connecting),
            Some(S::Connecting)
        );
        assert_eq!(
            transition_session_state(S::Connecting, S::Ready),
            Some(S::Ready)
        );
        assert_eq!(
            transition_session_state(S::Ready, S::Working),
            Some(S::Working)
        );
        assert_eq!(
            transition_session_state(S::Working, S::Waiting),
            Some(S::Waiting)
        );
        assert_eq!(
            transition_session_state(S::Waiting, S::Working),
            Some(S::Working)
        );
        assert_eq!(
            transition_session_state(S::Working, S::Ready),
            Some(S::Ready)
        );

        // Failed and Stopped are reachable from any state
        for from in [
            S::Connecting,
            S::Ready,
            S::Working,
            S::Waiting,
            S::Failed {
                reason: R::TimedOut,
            },
            S::Stopped,
        ] {
            assert!(can_transition_session_state(
                from,
                S::Failed {
                    reason: R::ProcessExited,
                }
            ));
            assert!(can_transition_session_state(from, S::Stopped));
        }

        // Recovery from Failed or Stopped
        assert!(can_transition_session_state(
            S::Failed {
                reason: R::RateLimited
            },
            S::Connecting
        ));
        assert!(can_transition_session_state(S::Stopped, S::Ready));

        // Invalid jumps
        assert_eq!(transition_session_state(S::Connecting, S::Working), None);
        assert_eq!(transition_session_state(S::Connecting, S::Waiting), None);
        assert_eq!(transition_session_state(S::Ready, S::Waiting), None);
        assert_eq!(transition_session_state(S::Stopped, S::Working), None);
    }

    #[test]
    fn session_queue_caps_at_five_and_removes_by_index() {
        let mut q = SessionQueue::default();
        for i in 1..=5 {
            assert!(q.enqueue(format!("msg-{i}")));
        }
        assert_eq!(q.len(), PAGE_ASSIST_MAX_QUEUE);
        // 6th item is rejected
        assert!(!q.enqueue("msg-6".to_owned()));
        assert_eq!(q.len(), 5);

        // Remove middle item by index
        assert_eq!(q.remove(2).as_deref(), Some("msg-3"));
        assert_eq!(q.items(), vec!["msg-1", "msg-2", "msg-4", "msg-5"]);
        // Out-of-bounds removal returns None
        assert_eq!(q.remove(10), None);

        // Now one slot is free again
        assert!(q.enqueue("msg-6".to_owned()));
        assert_eq!(q.items(), vec!["msg-1", "msg-2", "msg-4", "msg-5", "msg-6"]);
        assert_eq!(q.pop_front().as_deref(), Some("msg-1"));
        q.clear();
        assert!(q.is_empty());
    }

    #[test]
    fn global_stop_cancels_runs_clears_queues_and_sets_stopped() {
        let mut q = SessionQueue::default();
        assert!(q.enqueue("pending".to_owned()));
        assert_eq!(q.len(), 1);
        q.clear();
        assert!(q.is_empty());
        assert_eq!(
            transition_session_state(AssistSessionStateV1::Working, AssistSessionStateV1::Stopped),
            Some(AssistSessionStateV1::Stopped)
        );
    }
}
