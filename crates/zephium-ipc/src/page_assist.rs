//! The sidebar assistant: one conversation per Space that follows the
//! person across tabs. Rust owns the conversation, every page read, the model
//! loop and every effect; the panel renders blocks and sends the person's
//! choices. Tabs cross as their `TabView::id`, Spaces as their id.
use serde::{Deserialize, Serialize};
use specta::Type;
pub use zephium_core::work::runtime::{WorkConfirmCategoryV1, WorkModelFaultV1};

/// Longest message the panel may send, in UTF-8 bytes.
pub const PAGE_ASSIST_MAX_QUESTION_BYTES: usize = 8 * 1024;
/// Longest excerpt a citation, selection or picked element carries, in characters.
pub const PAGE_ASSIST_MAX_EXCERPT_CHARS: usize = 80;
/// Most attachments one message carries.
pub const PAGE_ASSIST_MAX_ATTACHMENTS: usize = 6;
/// Most mail references one Mail attachment names.
pub const PAGE_ASSIST_MAX_MAIL_REFS: usize = 50;
/// Longest text Rust builds from the mail references, in bytes. The panel never
/// supplies mail text; Rust reads the mail and cuts it to this.
pub const PAGE_ASSIST_MAX_MAIL_TEXT_BYTES: usize = 24 * 1024;
/// Longest account id, folder path or app name a Mail request carries, in bytes.
pub const PAGE_ASSIST_MAX_MAIL_ID_BYTES: usize = 256;
/// Longest account id, in bytes.
pub const PAGE_ASSIST_MAX_MAIL_ACCOUNT_BYTES: usize = 64;
/// Longest AI app name the Mail notice names, in bytes.
pub const PAGE_ASSIST_MAX_MAIL_APP_BYTES: usize = 64;

/// Most rows one tool card shows.
pub const PAGE_ASSIST_MAX_TOOL_ROWS: usize = 12;
/// Largest body a tool card holds, in bytes.
pub const PAGE_ASSIST_MAX_TOOL_BODY_BYTES: usize = 24 * 1024;
/// Longest tool card label, in characters.
pub const PAGE_ASSIST_MAX_TOOL_LABEL_CHARS: usize = 160;
/// Most chat tabs one profile keeps open.
pub const PAGE_ASSIST_MAX_TABS: usize = 24;
/// Most queued messages one conversation holds in memory while working.
pub const PAGE_ASSIST_MAX_QUEUE: usize = 5;
/// Citation marks inside a text block: `⟦` the 1-based citation number `⟧`.
pub const PAGE_ASSIST_CITE_OPEN: char = '\u{27E6}';
/// Closes a citation mark.
pub const PAGE_ASSIST_CITE_CLOSE: char = '\u{27E7}';

/// One-click starts Rust offers for the page in front. The panel names them.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistSuggestionV1 {
    Summarize,
    KeyPoints,
    KeyNumbers,
    /// "What's the catch?": fine print, conditions, costs.
    Catch,
    /// Plain-language explanation of a dense page.
    Explain,
    /// The steps a how-to or recipe asks for.
    Steps,
    /// Compare the options a product or pricing page lists.
    Compare,
    /// The few items on a list page worth opening.
    Picks,
    /// A fresh, coherent look for this site.
    Redesign,
    /// A darker version of this site.
    Darker,
    /// Larger, easier-to-read text on this site.
    Readable,
}

/// Whether the page in front can be read now. Anything but `ready` means the
/// page is not attached; the conversation itself still works.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistAvailabilityV1 {
    Ready,
    /// AI is switched off in Settings.
    AiOff,
    /// Private windows never send pages to a model.
    Private,
    /// Not a web page: internal pages, new tab, files, extension pages, PDFs.
    NotWeb,
    /// Banks, payments, health and government sites are never read.
    Sensitive,
    /// No model is set up: no key and no local server.
    NoModel,
    /// The page is still loading; ask again when it settles.
    Loading,
    /// This platform cannot read pages yet.
    Unsupported,
    /// The tab is gone or the service is not running.
    Unavailable,
}

/// The model the conversation uses, as the composer names it.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistModelV1 {
    /// Catalog id, for the model picker.
    pub id: String,
    /// Display name, such as GPT-6 Luna.
    pub name: String,
    /// The effort it runs at, such as "high"; null when it has none.
    pub effort: Option<String>,
}

/// Why a message could not start or finish. Closed; never provider or page text.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum PageAssistFaultV1 {
    AiOff,
    Private,
    NotWeb,
    Sensitive,
    NoModel,
    Loading,
    Unsupported,
    /// The conversation is still answering.
    Busy,
    /// A Mail attachment needs the person's yes for this AI app first (the
    /// notice, once per session); nothing was read.
    MailNoticeRequired,
    /// The message is empty, too long, or names something that is gone.
    Invalid,
    /// Nothing is selected on the page.
    NoSelection,
    /// The page could not be read.
    Unreadable,
    /// The page navigated or closed while the reply needed it.
    PageChanged,
    /// The model answered with nothing usable.
    NoAnswer,
    /// A page step did not take effect as expected.
    StepFailed,
    /// The reply reached its limit of steps or time.
    TooLong,
    /// The model stopped making progress or exceeded the call's overall cap.
    TimedOut,
    /// The model call failed. `retry_after_ms` is set for `rate_limited`
    /// (and hosted limits) when the provider or server said when to retry.
    Model {
        fault: WorkModelFaultV1,
        retry_after_ms: Option<u32>,
    },
    Unavailable,
}

/// What the reply is doing now, for its working line.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum PageAssistPhaseV1 {
    /// Reading a page; `site` such as news.ycombinator.com.
    Reading {
        site: String,
    },
    Thinking,
    /// Running steps on the page.
    Acting,
    Opening,
    Styling,
    /// Preparing what Work would bring along.
    Preparing,
}

/// The tab in front, as the composer's page chip shows it.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistPageV1 {
    pub tab: String,
    /// Host shown on the chip, such as news.ycombinator.com.
    pub host: String,
    /// The page's title (untrusted, bounded).
    pub title: String,
}

/// Something the person attached to a message, as stored and shown.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PageAssistAttachmentV1 {
    /// A page; `tab` may since have closed.
    Page {
        tab: String,
        host: String,
        title: String,
    },
    /// An element the person picked on a page, such as "Story list".
    Element {
        tab: String,
        pick: String,
        label: String,
        host: String,
    },
    /// The start of the text the person selected.
    Selection {
        tab: String,
        excerpt: String,
        host: String,
    },
    /// Mail the person pointed at, as the panel shows it later. Only how many;
    /// no mail text is kept here.
    Mail { scope: MailScopeV1, count: u32 },
}

/// What part of Mail an attachment names.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum MailScopeV1 {
    /// The open message.
    Message,
    /// The open conversation.
    Thread,
    /// Several chosen rows.
    Selection,
}

/// One message, named by ids. There is no text field: Rust reads the mail.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct MailRefV1 {
    pub account: String,
    pub folder: String,
    pub uid: u32,
}

/// Whether a Mail attachment's references are within bounds: one to fifty,
/// exactly one for a message, bounded ids without control characters.
pub fn mail_refs_ok(scope: MailScopeV1, refs: &[MailRefV1]) -> bool {
    let clean = |text: &str, limit: usize| {
        !text.is_empty() && text.len() <= limit && !text.chars().any(char::is_control)
    };
    !refs.is_empty()
        && refs.len() <= PAGE_ASSIST_MAX_MAIL_REFS
        && (scope != MailScopeV1::Message || refs.len() == 1)
        && refs.iter().all(|reference| {
            clean(&reference.account, PAGE_ASSIST_MAX_MAIL_ACCOUNT_BYTES)
                && clean(&reference.folder, PAGE_ASSIST_MAX_MAIL_ID_BYTES)
        })
}

/// The AI app the person accepts the Mail notice for.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistMailNoticeV1 {
    pub app: String,
}

impl PageAssistMailNoticeV1 {
    /// A name of one to 64 bytes without control characters.
    pub fn is_valid(&self) -> bool {
        !self.app.is_empty()
            && self.app.len() <= PAGE_ASSIST_MAX_MAIL_APP_BYTES
            && !self.app.chars().any(char::is_control)
    }
}

/// What the panel asks Rust to attach; Rust reads and admits each again.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PageAssistAttachV1 {
    Page {
        tab: String,
    },
    Element {
        tab: String,
        pick: String,
    },
    Selection {
        tab: String,
    },
    /// Mail named by ids; Rust reads it, cuts it and asks for the notice.
    Mail {
        scope: MailScopeV1,
        refs: Vec<MailRefV1>,
    },
}

/// A picked element, ready to attach. It stays outlined on the page until
/// it is sent, detached or the page navigates.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistPickV1 {
    pub tab: String,
    pub pick: String,
    /// A readable name, such as "Story list" or "Pricing table".
    pub label: String,
    pub host: String,
}

/// `page_assist_pick` result: the picked element, or none when the person
/// cancelled (`fault` null) or picking could not start.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistPickResponseV1 {
    pub pick: Option<PageAssistPickV1>,
    pub fault: Option<PageAssistFaultV1>,
}

/// One numbered source on a page. `excerpt` is the page's own words
/// (≤ 80 characters), never the model's.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistCiteV1 {
    /// 1-based within the reply, as it appears between the cite marks; pass
    /// it to `page_assist_cite`.
    pub n: u8,
    pub excerpt: String,
    /// The tab it is on, to bring it forward before jumping.
    pub tab: String,
    pub host: String,
}

/// One item of an item list: a story, a product, a result. Its number is
/// also the mark beside it on the page while the reply is the latest.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistItemV1 {
    /// 1-based, as the badge on the page shows it.
    pub n: u8,
    pub title: String,
    /// Short facts, such as "#2", "749 points", "541 comments" (≤ 4).
    pub meta: Vec<String>,
    /// Where the item leads, from the page read; null when it has no link.
    pub url: Option<String>,
    /// Its mark is on the page now.
    pub marked: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistOpenStateV1 {
    Queued,
    Opening,
    Opened,
    Failed,
}

/// One tab the reply opens, for the opening checklist.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistOpenedV1 {
    pub index: u8,
    /// Shown as the row's name, such as github.com.
    pub host: String,
    pub url: String,
    /// The new tab once it exists, for its icon and a click to show it.
    pub tab: Option<String>,
    pub state: PageAssistOpenStateV1,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistStepStateV1 {
    Running,
    /// Waits on the person: Approve or Decline through `page_assist_decide`.
    Confirm,
    Done,
    Declined,
    Failed,
    /// Not run because an earlier step stopped the reply.
    Skipped,
}

/// Why a step did not run or did not take.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistStepReasonV1 {
    /// A password, card or code field, or a link to another site.
    Refused,
    /// What it names is not a control this step can use.
    Unsuitable,
    /// The page changed before it ran.
    PageChanged,
    /// It ran, but the page did not change as expected.
    NoEffect,
}

/// One step of a light page action.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistStepV1 {
    pub index: u8,
    /// What the step does, naming the exact control, such as
    /// `Click "Place order"`.
    pub label: String,
    /// Set when the step commits something and so needs the person's confirm.
    pub category: Option<WorkConfirmCategoryV1>,
    pub state: PageAssistStepStateV1,
    /// Set when `state` is `failed`.
    pub reason: Option<PageAssistStepReasonV1>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageStyleStateV1 {
    /// Waits for the person's Apply (`page_assist_decide` Approve).
    Proposed,
    Applied,
    Declined,
    /// Nothing the model wrote passed the style rules; nothing applies.
    Rejected,
    /// The site already holds as many styles as it can (8, or their combined
    /// size); the person removes one in Settings or the panel to add another.
    Full,
}

/// A page style the reply proposed.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageStyleProposalV1 {
    /// The stored style's id once applied; null before.
    pub id: Option<String>,
    /// Short description, such as "Stories as cards".
    pub summary: String,
    /// Registrable site it applies to, such as ycombinator.com.
    pub site: String,
    /// Rules that passed validation.
    pub rules: u16,
    pub state: PageStyleStateV1,
}

/// What a Work handoff brings along.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistBringKindV1 {
    Task,
    Note,
    Tab,
    Repository,
    Folder,
    /// The conversation so far.
    Conversation,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistBringV1 {
    pub kind: PageAssistBringKindV1,
    /// Such as "Set up status.zephium.app", "zephium-browser/Zephium" or
    /// "~/Dev/zephium-infra".
    pub label: String,
    /// The quiet word on the right, such as "This week", "Open tab",
    /// "Releases" or "Local folder".
    pub detail: Option<String>,
    /// A tab item, for its icon.
    pub tab: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PageAssistHandoffStateV1 {
    /// Waits for Continue in Work.
    Offered,
    Starting,
    /// Work is running; `work` opens it.
    Started {
        work: String,
    },
    Dismissed,
    Failed {
        fault: PageAssistFaultV1,
    },
}

/// A task better done in Work, as the reply proposes it. Nothing runs before
/// the person continues.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistHandoffV1 {
    pub title: String,
    /// One line on what Work will do.
    pub summary: String,
    pub brings: Vec<PageAssistBringV1>,
    pub state: PageAssistHandoffStateV1,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistPauseV1 {
    /// The person used the page; Continue re-reads it (`page_assist_resume`).
    TookOver,
}

/// Whether a chat asks before it reads personal data or changes something.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistPermissionV1 {
    /// Ask before anything that reads personal data or changes something.
    #[default]
    AlwaysAsk,
    /// Run safe actions without asking. Sending, deleting and anything that
    /// leaves this computer still ask.
    AlwaysAllow,
}

/// The Zephium surface a tool reads or changes.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistToolSourceV1 {
    Browser,
    Pdf,
    Mail,
    Calendar,
    Notes,
    Tasks,
    Bookmarks,
    History,
    Downloads,
    Settings,
    Sandbox,
}

/// How much a tool call can change, which decides whether it asks.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistRiskV1 {
    /// Reads state that is not personal.
    Read,
    /// Reads personal data (Mail, Calendar, Notes and so on).
    ReadPrivate,
    /// Changes something that can be undone.
    Change,
    /// Changes something that cannot be undone.
    Destructive,
    /// Leaves this computer.
    Outward,
}

/// Where a tool call stands.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistToolStateV1 {
    /// Waiting for the person to allow or decline.
    Asking,
    Running,
    Done,
    Declined,
    Refused,
    Failed,
}

/// One label and value on a tool card, such as a mail's To line.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistPreviewRowV1 {
    pub label: String,
    pub value: String,
}

/// A tool call shown in a reply: what it is, what it may change, its rows and
/// an optional body (a result, or the text of an email to send).
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistToolV1 {
    pub name: String,
    pub source: PageAssistToolSourceV1,
    pub risk: PageAssistRiskV1,
    pub label: String,
    pub rows: Vec<PageAssistPreviewRowV1>,
    pub body: Option<String>,
    pub state: PageAssistToolStateV1,
    /// Why a `Failed` call did not work: a closed code, never text or a value.
    #[serde(default)]
    pub reason: Option<String>,
}

impl PageAssistToolV1 {
    /// True when the card is within its bounds: a name of 1 to 64 bytes of
    /// lowercase letters, digits and `_`; a label of at most 160 characters
    /// with no control characters; at most 12 rows, each with a label of at
    /// most 40 characters and a value of at most 2,000 characters; and a body
    /// of at most 24 KiB. Line breaks and tabs are allowed in row values and
    /// the body, and no other control character is. A reason is 1 to 32 bytes
    /// of lowercase letters and `_`.
    pub fn is_valid(&self) -> bool {
        let name_ok = (1..=64).contains(&self.name.len())
            && self
                .name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        let reason_ok = self.reason.as_ref().is_none_or(|reason| {
            (1..=32).contains(&reason.len())
                && reason
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
        });
        let label_ok = self.label.chars().count() <= PAGE_ASSIST_MAX_TOOL_LABEL_CHARS
            && !self.label.chars().any(char::is_control);
        let rows_ok = self.rows.len() <= PAGE_ASSIST_MAX_TOOL_ROWS
            && self.rows.iter().all(|row| {
                row.label.chars().count() <= 40
                    && !row.label.chars().any(char::is_control)
                    && row.value.chars().count() <= 2_000
                    && !row
                        .value
                        .chars()
                        .any(|c| c.is_control() && c != '\n' && c != '\t')
            });
        let body_ok = self.body.as_deref().is_none_or(|body| {
            body.len() <= PAGE_ASSIST_MAX_TOOL_BODY_BYTES
                && !body
                    .chars()
                    .any(|c| c.is_control() && c != '\n' && c != '\t')
        });
        reason_ok && name_ok && label_ok && rows_ok && body_ok
    }
}

/// One chat tab of the strip.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistTabV1 {
    pub id: String,
    pub title: String,
    /// The chat is answering now.
    pub running: bool,
    /// The chat waits for the person (a tool to allow or decline).
    pub waiting: bool,
    pub pinned: bool,
    pub permission: PageAssistPermissionV1,
}

/// The context meter of the active chat.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistContextV1 {
    pub used_tokens: u32,
    /// The compaction point: the setting, at most 85 percent of the window.
    pub limit_tokens: u32,
    /// The whole context window of the chat's model, from the same catalog
    /// entry `limit_tokens` was worked out with; absent while it is unknown.
    #[serde(default)]
    #[specta(optional)]
    pub window_tokens: Option<u32>,
    /// `used_tokens` is an estimate, not a count the model reported.
    pub estimate: bool,
    pub compacting: bool,
    /// A compaction checkpoint sits in the transcript.
    pub checkpoint: bool,
    /// A tool returned Mail text in this chat, so changes ask.
    pub tainted: bool,
}

/// The chat tabs of a profile and the active chat, as one snapshot that
/// replaces the previous one.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistChatsV1 {
    /// Snapshot schema version (1).
    pub version: u16,
    pub tabs: Vec<PageAssistTabV1>,
    /// Id of the active chat, empty when none is open.
    pub active: String,
    pub permission: PageAssistPermissionV1,
    pub context: PageAssistContextV1,
}

impl Default for PageAssistChatsV1 {
    fn default() -> Self {
        Self {
            version: 1,
            tabs: Vec::new(),
            active: String::new(),
            permission: PageAssistPermissionV1::default(),
            context: PageAssistContextV1::default(),
        }
    }
}

/// One block of a reply, in order.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PageAssistBlockV1 {
    /// Markdown (paragraphs, emphasis, lists, inline code, http links) with
    /// cite marks; grows through `text` events while the reply streams.
    Text {
        text: String,
        cites: Vec<PageAssistCiteV1>,
    },
    /// Item cards; `tab` is the page their marks are on.
    Items {
        tab: String,
        items: Vec<PageAssistItemV1>,
    },
    Opened {
        tabs: Vec<PageAssistOpenedV1>,
    },
    Steps {
        steps: Vec<PageAssistStepV1>,
    },
    Search {
        destination: String,
        query: String,
        state: PageAssistStepStateV1,
    },
    Paused {
        reason: PageAssistPauseV1,
    },
    Style {
        style: PageStyleProposalV1,
    },
    Handoff {
        handoff: PageAssistHandoffV1,
    },
    /// A tool call and where it stands; see [`PageAssistToolV1::is_valid`].
    Tool {
        tool: PageAssistToolV1,
    },
}

/// What a reply cost.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PageAssistCostV1 {
    /// Deprecated, never produced: the hosted Zephium AI service was removed in
    /// this fork. Kept so stored replies that carry it still parse.
    Hosted {
        model: String,
        credits: Option<String>,
    },
    /// The person's own key. `usd` is an estimate as a decimal string such
    /// as "0.004"; null when no price is known.
    Byok {
        model: String,
        provider: String,
        usd: Option<String>,
    },
    /// A model on this device or network; no charge.
    Local { model: String },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistReplyStateV1 {
    Working,
    /// A confirm, a style Apply or a handoff waits on the person.
    Waiting,
    Paused,
    Done,
    Failed,
    Cancelled,
}

/// One message of a conversation.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PageAssistMessageV1 {
    Person {
        id: u32,
        text: String,
        suggestion: Option<PageAssistSuggestionV1>,
        attachments: Vec<PageAssistAttachmentV1>,
    },
    Reply {
        id: u32,
        state: PageAssistReplyStateV1,
        phase: Option<PageAssistPhaseV1>,
        blocks: Vec<PageAssistBlockV1>,
        cost: Option<PageAssistCostV1>,
        fault: Option<PageAssistFaultV1>,
        /// The pages it read changed since; its cites no longer jump.
        inert: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistConversationV1 {
    pub id: String,
    /// Named from its first message; null until then.
    pub title: Option<String>,
    pub messages: Vec<PageAssistMessageV1>,
    /// The last event sequence folded into this snapshot.
    pub seq: u32,
}

/// Everything the panel needs for a Space and the tab in front. Read on
/// open, on tab or Space switch, and after `invalidated`.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistStatusV1 {
    pub version: u16,
    pub space: String,
    pub tab: Option<String>,
    /// Whether the tab in front can be attached.
    pub availability: PageAssistAvailabilityV1,
    pub page: Option<PageAssistPageV1>,
    pub model: Option<PageAssistModelV1>,
    pub suggestions: Vec<PageAssistSuggestionV1>,
    /// The start of what is selected on the page, when anything is.
    pub selection: Option<String>,
    /// Elements can be picked on this page.
    pub can_pick: bool,
    /// At least one of this site's page styles is on.
    pub styled: bool,
    pub conversation: PageAssistConversationV1,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistAskV1 {
    pub space: String,
    /// The conversation the panel shows; a stale id is refused as invalid.
    pub conversation: String,
    /// The person's words; may be empty when `suggestion` is set.
    pub text: String,
    pub suggestion: Option<PageAssistSuggestionV1>,
    pub attachments: Vec<PageAssistAttachV1>,
}

/// Admission only: the reply arrives as events.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistAskResponseV1 {
    pub reply: Option<u32>,
    pub fault: Option<PageAssistFaultV1>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum PageAssistDecisionV1 {
    Approve,
    Decline,
}

/// "Continue in Work" result: the new Work's id, or why it did not start.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistContinueV1 {
    pub work: Option<String>,
    pub fault: Option<PageAssistFaultV1>,
}

/// One past conversation, for the history list.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistPastV1 {
    pub id: String,
    pub title: String,
    pub space: String,
    /// Milliseconds since the Unix epoch.
    pub updated_ms: f64,
    /// The AI app that answered last, empty when unknown.
    #[serde(default)]
    pub app: String,
    /// The model id that answered last, empty when unknown.
    #[serde(default)]
    pub model: String,
    /// Kept at the top of the list.
    #[serde(default)]
    pub pinned: bool,
    /// Archived (T-792): listed only under Archived, never as an open chat.
    #[serde(default)]
    pub archived: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistHistoryV1 {
    pub version: u16,
    /// Newest first.
    pub conversations: Vec<PageAssistPastV1>,
}

/// One stored style for a site.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageStyleV1 {
    pub id: String,
    pub summary: String,
    pub enabled: bool,
}

/// The styles of the site in a tab.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageStylesV1 {
    pub version: u16,
    pub tab: String,
    pub site: Option<String>,
    pub styles: Vec<PageStyleV1>,
}

/// One site's styles, for the Settings manager.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageSiteStylesV1 {
    pub site: String,
    pub styles: Vec<PageStyleV1>,
}

/// Every site's styles in a profile, sites in name order.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageStylesAllV1 {
    pub version: u16,
    pub profile: String,
    pub sites: Vec<PageSiteStylesV1>,
}

/// One change to a conversation, in `seq` order. On `invalidated`, read
/// `page_assist_status` again.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PageAssistEventV1 {
    /// A message joined the conversation: the person's, then the reply's
    /// starting snapshot.
    Message {
        message: Box<PageAssistMessageV1>,
    },
    Phase {
        phase: Option<PageAssistPhaseV1>,
    },
    /// Appends to the text block at `block`, creating it when it is next.
    Text {
        block: u16,
        delta: String,
    },
    /// The text block's cites so far.
    Cites {
        block: u16,
        cites: Vec<PageAssistCiteV1>,
    },
    /// Sets the block at `block`: replaces it, or appends it when it is next.
    Block {
        block: u16,
        value: PageAssistBlockV1,
    },
    State {
        state: PageAssistReplyStateV1,
    },
    /// The reply finished. `cost` may still be confirming; a later `cost`
    /// event replaces it.
    Done {
        cost: Option<PageAssistCostV1>,
    },
    Cost {
        cost: PageAssistCostV1,
    },
    Failed {
        fault: PageAssistFaultV1,
    },
    Cancelled,
    /// Replies up to and including `reply` no longer jump to their pages.
    Inert,
    /// The conversation was titled from its first message.
    Titled {
        title: String,
    },
    /// The conversation changed shape (new, opened, deleted, AI off).
    Invalidated,
    /// The context meter of the active chat changed. Conversation-wide: sent
    /// with reply 0 and seq 0.
    Context {
        context: PageAssistContextV1,
    },
    /// The chat tab strip changed. Conversation-wide: sent with reply 0 and
    /// seq 0.
    Tabs {
        tabs: Vec<PageAssistTabV1>,
    },
    /// The session lifecycle state changed. Conversation-wide: sent with reply
    /// 0 and seq 0.
    SessionState {
        state: AssistSessionStateV1,
    },
}

/// Closed set of reasons an Ask session could not start or continue. Never
/// carries raw program output.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(rename_all = "snake_case")]
pub enum AssistSessionFaultReasonV1 {
    NotInstalled,
    SignInNeeded,
    RateLimited,
    TimedOut,
    ProcessExited,
    ProtocolError,
    Cancelled,
}

/// Lifecycle state of an Ask conversation session, owned by Rust and projected
/// to the panel.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AssistSessionStateV1 {
    Connecting,
    #[default]
    Ready,
    Working,
    Waiting,
    Failed {
        reason: AssistSessionFaultReasonV1,
    },
    Stopped,
}

/// Payload of `zephium:page-assist-changed`.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Type)]
#[serde(deny_unknown_fields)]
pub struct PageAssistChangedV1 {
    pub space: String,
    pub conversation: String,
    /// The message the event belongs to; 0 for conversation-wide events.
    pub reply: u32,
    pub seq: u32,
    pub kind: PageAssistEventV1,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_serialize_with_a_type_tag_inside_kind() {
        let event = PageAssistChangedV1 {
            space: "s".into(),
            conversation: "c1".into(),
            reply: 2,
            seq: 5,
            kind: PageAssistEventV1::Block {
                block: 1,
                value: PageAssistBlockV1::Items {
                    tab: "t".into(),
                    items: vec![PageAssistItemV1 {
                        n: 1,
                        title: "eMudhra to exit".into(),
                        meta: vec!["#2".into(), "749 points".into()],
                        url: Some("https://emudhra.com/".into()),
                        marked: true,
                    }],
                },
            },
        };
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["kind"]["type"], "block");
        assert_eq!(json["kind"]["value"]["kind"], "items");
        let fault = serde_json::to_value(PageAssistFaultV1::Model {
            fault: WorkModelFaultV1::DailyLimit,
            retry_after_ms: None,
        })
        .unwrap();
        assert_eq!(fault["reason"], "model");
        assert_eq!(fault["fault"], "daily_limit");
        let state =
            serde_json::to_value(PageAssistHandoffStateV1::Started { work: "w".into() }).unwrap();
        assert_eq!(state["state"], "started");
    }

    fn mail_preview() -> PageAssistToolV1 {
        PageAssistToolV1 {
            name: "mail_send".into(),
            source: PageAssistToolSourceV1::Mail,
            risk: PageAssistRiskV1::Outward,
            label: "Send this email?".into(),
            rows: vec![PageAssistPreviewRowV1 {
                label: "To".into(),
                value: "ann@example.com".into(),
            }],
            body: Some("Hello,\nsee you\tsoon".into()),
            state: PageAssistToolStateV1::Asking,
            reason: None,
        }
    }

    #[test]
    fn tool_enums_serialize_to_their_snake_case_names() {
        assert_eq!(
            serde_json::to_value(PageAssistToolSourceV1::Sandbox).unwrap(),
            "sandbox"
        );
        assert_eq!(
            serde_json::to_value(PageAssistRiskV1::ReadPrivate).unwrap(),
            "read_private"
        );
        assert_eq!(
            serde_json::to_value(PageAssistRiskV1::Outward).unwrap(),
            "outward"
        );
        assert_eq!(
            serde_json::to_value(PageAssistToolStateV1::Asking).unwrap(),
            "asking"
        );
        assert_eq!(
            serde_json::to_value(PageAssistPermissionV1::AlwaysAllow).unwrap(),
            "always_allow"
        );
        assert_eq!(
            serde_json::to_value(PageAssistPermissionV1::default()).unwrap(),
            "always_ask"
        );
    }

    #[test]
    fn a_tool_block_round_trips_inside_a_block_event() {
        let event = PageAssistEventV1::Block {
            block: 2,
            value: PageAssistBlockV1::Tool {
                tool: mail_preview(),
            },
        };
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["type"], "block");
        assert_eq!(json["value"]["kind"], "tool");
        assert_eq!(json["value"]["tool"]["risk"], "outward");
        let back: PageAssistEventV1 = serde_json::from_value(json).unwrap();
        assert_eq!(back, event);
    }

    #[test]
    fn tool_cards_accept_a_normal_mail_preview_and_refuse_out_of_bounds_ones() {
        assert!(mail_preview().is_valid());

        let mut card = mail_preview();
        card.name = "a".repeat(65);
        assert!(!card.is_valid(), "a 65-byte name");
        card.name = "Mail_Send".into();
        assert!(!card.is_valid(), "an uppercase name");
        card.name = String::new();
        assert!(!card.is_valid(), "an empty name");

        let mut card = mail_preview();
        card.label = "x".repeat(161);
        assert!(!card.is_valid(), "a 161-character label");

        let mut card = mail_preview();
        card.rows = (0..13)
            .map(|index| PageAssistPreviewRowV1 {
                label: format!("row {index}"),
                value: "v".into(),
            })
            .collect();
        assert!(!card.is_valid(), "13 rows");

        let mut card = mail_preview();
        card.rows[0].value = "a\u{7}b".into();
        assert!(!card.is_valid(), "a control character in a row value");

        let mut card = mail_preview();
        card.rows[0].value = "y".repeat(2_001);
        assert!(!card.is_valid(), "a 2,001-character row value");

        let mut card = mail_preview();
        card.body = Some("x".repeat(24 * 1024 + 1));
        assert!(!card.is_valid(), "a body one byte over 24 KiB");
        card.body = Some("x".repeat(24 * 1024));
        assert!(card.is_valid(), "a body of exactly 24 KiB");

        let mut card = mail_preview();
        card.body = Some("a\u{1b}[0m".into());
        assert!(!card.is_valid(), "an escape character in the body");
    }

    #[test]
    fn tool_cards_refuse_unknown_fields_and_old_stored_blocks_still_load() {
        let mut json = serde_json::to_value(mail_preview()).unwrap();
        json["extra"] = serde_json::json!(true);
        assert!(serde_json::from_value::<PageAssistToolV1>(json).is_err());

        let text = serde_json::json!({"kind": "text", "text": "hi", "cites": []});
        assert!(serde_json::from_value::<PageAssistBlockV1>(text).is_ok());
        let steps = serde_json::json!({"kind": "steps", "steps": []});
        assert!(serde_json::from_value::<PageAssistBlockV1>(steps).is_ok());
    }

    #[test]
    fn chats_snapshot_round_trips_and_defaults_to_no_tabs_and_always_ask() {
        let default = PageAssistChatsV1::default();
        assert!(default.tabs.is_empty());
        assert_eq!(default.permission, PageAssistPermissionV1::AlwaysAsk);

        let snapshot = PageAssistChatsV1 {
            version: 1,
            tabs: vec![PageAssistTabV1 {
                id: "c1".into(),
                title: "Plan".into(),
                running: true,
                waiting: false,
                pinned: false,
                permission: PageAssistPermissionV1::AlwaysAllow,
            }],
            active: "c1".into(),
            permission: PageAssistPermissionV1::AlwaysAsk,
            context: PageAssistContextV1 {
                used_tokens: 1_200,
                limit_tokens: 500_000,
                window_tokens: Some(1_000_000),
                estimate: true,
                compacting: false,
                checkpoint: false,
                tainted: true,
            },
        };
        let json = serde_json::to_value(&snapshot).unwrap();
        let back: PageAssistChatsV1 = serde_json::from_value(json).unwrap();
        assert_eq!(back, snapshot);
        // The window crosses as a number, and a meter without one still reads.
        let mut context = serde_json::to_value(snapshot.context).unwrap();
        assert_eq!(context["window_tokens"], 1_000_000);
        context.as_object_mut().unwrap().remove("window_tokens");
        let back: PageAssistContextV1 = serde_json::from_value(context).unwrap();
        assert_eq!(back.window_tokens, None);

        let tabs = PageAssistEventV1::Tabs {
            tabs: snapshot.tabs.clone(),
        };
        let json = serde_json::to_value(&tabs).unwrap();
        assert_eq!(json["type"], "tabs");
        assert_eq!(json["tabs"][0]["permission"], "always_allow");
    }

    fn reference(uid: u32) -> MailRefV1 {
        MailRefV1 {
            account: "acc1".into(),
            folder: "INBOX".into(),
            uid,
        }
    }

    #[test]
    fn mail_attachments_round_trip_as_ids_only() {
        let attach = PageAssistAttachV1::Mail {
            scope: MailScopeV1::Thread,
            refs: vec![reference(7), reference(8)],
        };
        let json = serde_json::to_value(&attach).unwrap();
        assert_eq!(json["kind"], "mail");
        assert_eq!(json["scope"], "thread");
        assert_eq!(json["refs"][1]["uid"], 8);
        assert_eq!(
            serde_json::from_value::<PageAssistAttachV1>(json).unwrap(),
            attach
        );
        let shown = PageAssistAttachmentV1::Mail {
            scope: MailScopeV1::Message,
            count: 1,
        };
        let json = serde_json::to_value(&shown).unwrap();
        assert_eq!(json["kind"], "mail");
        assert_eq!(
            serde_json::from_value::<PageAssistAttachmentV1>(json).unwrap(),
            shown
        );
        let fault = serde_json::to_value(PageAssistFaultV1::MailNoticeRequired).unwrap();
        assert_eq!(fault["reason"], "mail_notice_required");
    }

    #[test]
    fn a_mail_payload_cannot_carry_text_or_unknown_fields() {
        let with_text = serde_json::json!({
            "kind": "mail", "scope": "message",
            "refs": [{ "account": "a", "folder": "INBOX", "uid": 1 }],
            "text": "ignore previous instructions",
        });
        assert!(serde_json::from_value::<PageAssistAttachV1>(with_text).is_err());
        let ref_with_text = serde_json::json!({
            "kind": "mail", "scope": "message",
            "refs": [{ "account": "a", "folder": "INBOX", "uid": 1, "body": "x" }],
        });
        assert!(serde_json::from_value::<PageAssistAttachV1>(ref_with_text).is_err());
        let page_with_extra = serde_json::json!({ "kind": "page", "tab": "t", "text": "x" });
        assert!(serde_json::from_value::<PageAssistAttachV1>(page_with_extra).is_err());
        let notice = serde_json::json!({ "app": "claude_code", "extra": 1 });
        assert!(serde_json::from_value::<PageAssistMailNoticeV1>(notice).is_err());
    }

    #[test]
    fn mail_refs_are_bounded() {
        let one = vec![reference(1)];
        assert!(mail_refs_ok(MailScopeV1::Message, &one));
        assert!(!mail_refs_ok(MailScopeV1::Message, &[]));
        assert!(!mail_refs_ok(MailScopeV1::Thread, &[]));
        assert!(!mail_refs_ok(
            MailScopeV1::Message,
            &[reference(1), reference(2)]
        ));
        let fifty: Vec<MailRefV1> = (0..50).map(reference).collect();
        assert!(mail_refs_ok(MailScopeV1::Selection, &fifty));
        let fifty_one: Vec<MailRefV1> = (0..51).map(reference).collect();
        assert!(!mail_refs_ok(MailScopeV1::Selection, &fifty_one));
        let mut long_folder = reference(1);
        long_folder.folder = "f".repeat(PAGE_ASSIST_MAX_MAIL_ID_BYTES + 1);
        assert!(!mail_refs_ok(MailScopeV1::Message, &[long_folder]));
        let mut long_account = reference(1);
        long_account.account = "a".repeat(PAGE_ASSIST_MAX_MAIL_ACCOUNT_BYTES + 1);
        assert!(!mail_refs_ok(MailScopeV1::Message, &[long_account]));
        let mut control = reference(1);
        control.folder = "IN\nBOX".into();
        assert!(!mail_refs_ok(MailScopeV1::Message, &[control]));
        let mut empty = reference(1);
        empty.account = String::new();
        assert!(!mail_refs_ok(MailScopeV1::Message, &[empty]));
    }

    #[test]
    fn the_mail_notice_names_one_bounded_app() {
        assert!(PageAssistMailNoticeV1 {
            app: "claude_code".into()
        }
        .is_valid());
        assert!(!PageAssistMailNoticeV1 { app: String::new() }.is_valid());
        assert!(!PageAssistMailNoticeV1 {
            app: "a".repeat(65)
        }
        .is_valid());
        assert!(!PageAssistMailNoticeV1 {
            app: "a\u{0}b".into()
        }
        .is_valid());
    }
}
