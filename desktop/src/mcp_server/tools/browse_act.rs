//! Browsing tools for outside AI apps in their own visible agent tab (T-1090):
//! open, read, scroll, click, type, select and press. There is no tab argument: a
//! call always works on the tab `agent_tab` holds for the app, and ends when
//! the person stops that tab. Steps go through the page port of the Ask
//! service, which judges each one against the exact read its ref came from.
//!
//! A step that signs in, buys or submits by `browse_classify`, or that the page
//! rules judge as a commit (it submits, sends, buys, deletes or saves, or its
//! effect cannot be told), needs the person's yes (T-1091). The handler asks
//! [`judge`] first and shows the card; the yes counts for that one element of
//! that one readout. On a payment page no step runs at all.
//!
//! Diagnostics lines name the tool and the outcome only.
#![cfg(feature = "work-product")]

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use zephium_core::ids::{ItemId, ProfileId};
use zephium_core::work::model::WorkModelTool;
use zephium_engine::page_reader::{planned_read, PageRead};
use zephium_ipc::page_assist::WorkConfirmCategoryV1;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::core::actions::{
    press, Direction, Key, Verb, Wait, MAX_VALUE_CHARS, MAX_WAIT_SECONDS,
};
use zephium_work_composition::page_assist::port::{
    BoxFuture, FieldKind, PagePort, Passage, ReadFailure, Readout, Role, StepEffect, StepFailure,
    StepRequest, TabFacts,
};

use super::browse::{one_line, passage_line, private_now, render_with};
use super::browse_classify::{classify, ActClass, Embedded, Reason};
use crate::mcp_server::{agent_tab, line, lock, refused_window};

const OPEN: &str = "browse_open";
const READ: &str = "browse_read";
const SCROLL: &str = "browse_scroll";
const CLICK: &str = "browse_click";
const TYPE: &str = "browse_type";
const SELECT: &str = "browse_select";

const MAX_URL_CHARS: usize = 8192;
const MAX_REF_CHARS: usize = 6;
const MAX_TEXT_CHARS: usize = 2000;
/// Longest name of a key, in characters.
const MAX_KEY_CHARS: usize = 16;
const MAX_OPTION_CHARS: usize = 200;
/// Most screens one scroll call moves.
const MAX_SCROLL: u64 = 10;
/// Longest host shown in a preview, in characters.
const HOST_CHARS: usize = 100;
/// Longest button or field text shown in a preview, in characters.
const ACTION_CHARS: usize = 80;
/// How long a page may take to become readable.
const LOAD_WAIT: Duration = Duration::from_secs(10);
const LOAD_POLL: Duration = Duration::from_millis(100);
/// Pause before a page that did not give a readout is read again.
const READ_RETRY: Duration = Duration::from_millis(200);
/// Pause between two looks for a text a read waits for.
const WAIT_POLL: Duration = Duration::from_millis(500);
/// Looks for a refused new window after a click, press or submit.
const NEW_WINDOW_LOOKS: u32 = 10;
/// Pause between two looks for a refused new window.
const NEW_WINDOW_WAIT: Duration = Duration::from_millis(50);

/// The browsing tools of the agent tab. It needs no app handle.
pub(crate) struct McpBrowseActTools;

/// A checked call.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Call {
    Open { url: String },
    Read { wait: Option<Wait> },
    Scroll { direction: Direction, amount: u64 },
    Act(Act),
}

/// A step on one element of the last readout.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Act {
    verb: Verb,
    target: u16,
    value: Option<String>,
}

/// The one element of the one readout a yes of the person is for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Pinned {
    tab: String,
    epoch: u64,
    read: u64,
    target: u16,
}

/// A step that waits for the person, and what the card shows.
#[derive(Clone, Debug)]
pub(crate) struct Asked {
    pub(crate) preview: ToolPreview,
    pub(crate) pinned: Pinned,
}

#[cfg(test)]
impl Asked {
    /// A card labelled `label`, for the tests of the call path.
    pub(crate) fn sample(label: &str) -> Self {
        Self {
            preview: ToolPreview {
                label: label.to_owned(),
                ..ToolPreview::default()
            },
            pinned: Pinned {
                tab: "t1".to_owned(),
                epoch: 1,
                read: 1,
                target: 1,
            },
        }
    }
}

/// What the handler does with a call before the access rules decide.
#[derive(Clone, Debug)]
pub(crate) enum Judged {
    /// Nothing special: the class of its catalog row counts.
    Plain,
    /// It counts as outward, so the person is asked.
    Ask(Box<Asked>),
    /// The page takes a payment: refused.
    Payment,
}

tokio::task_local! {
    /// The yes the running call was given.
    static APPROVED: Pinned;
}

/// Runs `work`, a call the person approved for `pinned`.
pub(crate) async fn approved<T>(pinned: Pinned, work: impl Future<Output = T>) -> T {
    APPROVED.scope(pinned, work).await
}

/// Why a call stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stop {
    /// The app has no agent tab.
    NoTab,
    /// The page is not the one the ref was read from.
    Changed,
    /// A password, card or one-time code field.
    Protected,
    /// The step needs the person's yes.
    NeedsPerson,
    /// The page takes a payment card.
    Payment,
    /// A file field, which only the person fills.
    PersonPicks,
    /// No such ref, or the element cannot take this step.
    Unsuitable,
    /// The page cannot be read or used now.
    Unavailable,
}

impl Stop {
    /// The closed refusal the app gets; the tool descriptions say what to do.
    fn refusal(self) -> ToolRefusal {
        match self {
            Self::NoTab => ToolRefusal::NotFound,
            Self::PersonPicks => ToolRefusal::PersonPicksFile,
            Self::Changed | Self::Protected | Self::Unsuitable => ToolRefusal::Invalid,
            Self::NeedsPerson | Self::Payment | Self::Unavailable => ToolRefusal::Unavailable,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::NoTab => "no_tab",
            Self::Changed => "page_changed",
            Self::Protected => "protected",
            Self::NeedsPerson => "needs_person",
            Self::Payment => "payment_page",
            Self::PersonPicks => "person_picks_file",
            Self::Unsuitable => "unsuitable",
            Self::Unavailable => "unavailable",
        }
    }
}

/// The last readout an app got of its agent tab: what its refs mean.
#[derive(Clone, Debug)]
struct LastRead {
    tab: String,
    epoch: u64,
    read: u64,
    elements: HashMap<u16, Element>,
    /// The readout without field values, for the class of a step.
    seen: Readout,
    /// The page has a field for a payment card.
    card_field: bool,
    /// What the page embeds beside what was read.
    embedded: Embedded,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Element {
    role: Role,
    /// A link to something that is no web page.
    opaque_link: bool,
}

impl LastRead {
    fn new(tab: &str, readout: &Readout) -> Self {
        let mut seen = readout.clone();
        for passage in &mut seen.passages {
            passage.value = None;
        }
        Self {
            seen,
            card_field: false,
            embedded: Embedded::None,
            tab: tab.to_owned(),
            epoch: readout.epoch,
            read: readout.read,
            elements: readout
                .passages
                .iter()
                .filter(|passage| actionable(passage.role))
                .map(|passage| {
                    let element = Element {
                        role: passage.role,
                        opaque_link: passage.role == Role::Link { same_site: false }
                            && passage.href.is_none(),
                    };
                    (passage.id, element)
                })
                .collect(),
        }
    }

    /// What `act` counts as on this page.
    fn class_of(&self, act: &Act) -> ActClass {
        if self.card_field {
            return ActClass::PaymentPage;
        }
        classify(&self.seen, self.embedded, act.target, act.verb)
    }

    fn is_of(&self, tab: &str, epoch: u64) -> bool {
        self.tab == tab && self.epoch == epoch
    }
}

/// The last readout of each app, by app id.
static LAST: LazyLock<Mutex<HashMap<String, LastRead>>> = LazyLock::new(Mutex::default);

/// Whether a passage gets a ref.
fn actionable(role: Role) -> bool {
    matches!(
        role,
        Role::Link { .. }
            | Role::Button
            | Role::Field(_)
            | Role::Checkbox { .. }
            | Role::Select
            | Role::Slider
    )
}

/// The passage number of a ref such as `e12`, in its one spelling.
fn parse_ref(text: &str) -> Option<u16> {
    let digits = text.strip_prefix('e')?;
    let plain = digits.bytes().all(|b| b.is_ascii_digit());
    let padded = digits.len() > 1 && digits.starts_with('0');
    if !plain || padded {
        return None;
    }
    digits.parse().ok()
}

/// A passage as `page_read` writes it, with its ref in front when it has one.
fn ref_line(passage: &Passage) -> Option<String> {
    let text = passage_line(passage)?;
    Some(match passage.role {
        Role::Link { .. } => format!("e{} [link: {text}]", passage.id),
        role if actionable(role) => format!("e{} {text}", passage.id),
        _ => text,
    })
}

fn parse(name: &str, args: &Value) -> Result<Call, ToolRefusal> {
    let keys: &[&str] = match name {
        OPEN => &["url"],
        READ => &["wait_text", "wait_seconds"],
        SCROLL => &["direction", "amount"],
        CLICK => &["ref"],
        TYPE => &["ref", "text", "key"],
        SELECT => &["ref", "option"],
        _ => return Err(ToolRefusal::NotFound),
    };
    if !only_keys(args, keys) {
        return Err(ToolRefusal::Invalid);
    }
    let act = |verb, value: Option<(&str, usize)>| {
        let target = str_arg(args, "ref", MAX_REF_CHARS).and_then(|text| parse_ref(&text))?;
        let value = match value {
            Some((key, max)) => Some(str_arg(args, key, max)?),
            None => None,
        };
        Some(Call::Act(Act {
            verb,
            target,
            value,
        }))
    };
    match name {
        OPEN => str_arg(args, "url", MAX_URL_CHARS).map(|url| Call::Open { url }),
        READ => wait_of(args).map(|wait| Call::Read { wait }),
        SCROLL => {
            let direction = match args.get("direction").and_then(Value::as_str) {
                Some("up") => Direction::Up,
                Some("down") => Direction::Down,
                _ => return Err(ToolRefusal::Invalid),
            };
            match args.get("amount") {
                None => Some(1),
                Some(_) => uint_arg(args, "amount", 1, MAX_SCROLL),
            }
            .map(|amount| Call::Scroll { direction, amount })
        }
        CLICK => act(Verb::Click, None),
        // A key in place of text.
        TYPE if args.get("key").is_some() => {
            if args.get("text").is_some() {
                return Err(ToolRefusal::Invalid);
            }
            let key = str_arg(args, "key", MAX_KEY_CHARS);
            match (key.as_deref().and_then(press), act(Verb::Press, None)) {
                (Some((verb, key)), Some(Call::Act(step))) => Some(Call::Act(Act {
                    verb,
                    value: key.map(str::to_owned),
                    ..step
                })),
                _ => None,
            }
        }
        TYPE => act(Verb::Fill, Some(("text", MAX_TEXT_CHARS))),
        _ => act(Verb::Select, Some(("option", MAX_OPTION_CHARS))),
    }
    .ok_or(ToolRefusal::Invalid)
}

/// The wait a read asks for, if any; outside its limits is none at all.
fn wait_of(args: &Value) -> Option<Option<Wait>> {
    let text = args.get("wait_text");
    let seconds = args.get("wait_seconds");
    if text.is_none() && seconds.is_none() {
        return Some(None);
    }
    let text = match text {
        Some(text) => Some(text.as_str()?),
        None => None,
    };
    let seconds = match seconds {
        Some(seconds) => Some(seconds.as_u64()?),
        None => None,
    };
    Wait::new(text, seconds).map(Some)
}

/// The step `act` asks for, when its ref is one of the last readout and that
/// readout is of the page `tab` shows now. Pure.
fn admit(last: Option<&LastRead>, tab: &str, epoch: u64, act: &Act) -> Result<StepRequest, Stop> {
    let last = last
        .filter(|last| last.is_of(tab, epoch))
        .ok_or(Stop::Changed)?;
    let element = last.elements.get(&act.target).ok_or(Stop::Unsuitable)?;
    if matches!(element.role, Role::Field(kind) if kind.protected()) {
        return Err(Stop::Protected);
    }
    if element.role == Role::Field(FieldKind::File) {
        return Err(Stop::PersonPicks);
    }
    let fits = match act.verb {
        Verb::Click => {
            !matches!(element.role, Role::Field(_) | Role::Slider) && !element.opaque_link
        }
        // A search box with suggestions reads as a select; the page rules
        // tell it from a plain drop-down, and the browser's own slider from
        // one the page scripts itself.
        Verb::Fill => matches!(element.role, Role::Field(_) | Role::Select | Role::Slider),
        Verb::Select => element.role == Role::Select,
        // Return where it submits; a button or link is clicked instead.
        Verb::Submit => matches!(element.role, Role::Field(_) | Role::Select),
        Verb::Press => !matches!(element.role, Role::Link { .. }),
        _ => false,
    };
    if !fits {
        return Err(Stop::Unsuitable);
    }
    Ok(StepRequest {
        verb: act.verb,
        read: last.read,
        target: Some(act.target),
        direction: None,
        value: act.value.clone(),
    })
}

/// The class of a step once the page rules have judged it too.
fn with_effect(class: ActClass, effect: StepEffect) -> ActClass {
    match (class, effect) {
        (ActClass::Plain, StepEffect::Commit(WorkConfirmCategoryV1::Purchase)) => {
            ActClass::Outward(Reason::Purchase)
        }
        (ActClass::Plain, StepEffect::Commit(_)) => ActClass::Outward(Reason::Submit),
        (class, _) => class,
    }
}

/// Whether a step of `class` on `pinned` may run, given the yes the call has.
/// A yes for another element or readout never counts.
fn allowed(class: ActClass, pinned: &Pinned, yes: Option<&Pinned>) -> Result<(), Stop> {
    match (class, yes) {
        (ActClass::PaymentPage, _) => Err(Stop::Payment),
        (_, Some(yes)) if yes != pinned => Err(Stop::Changed),
        (ActClass::Outward(_), None) => Err(Stop::NeedsPerson),
        (ActClass::Outward(_), Some(_)) | (ActClass::Plain, _) => Ok(()),
    }
}

/// A step judged against the page `tab` shows now.
struct Weighed {
    step: StepRequest,
    class: ActClass,
    pinned: Pinned,
    /// The element's text, for the card.
    action: String,
    host: String,
}

fn weigh(
    page: &dyn PagePort,
    app_id: &str,
    tab: &str,
    profile: ProfileId,
    act: &Act,
) -> Result<Weighed, Stop> {
    let facts = facts_of(page, tab, profile).ok_or(Stop::NoTab)?;
    let epoch = facts.epoch;
    let (step, class, action) = {
        let kept = lock(&LAST);
        let last = kept.get(app_id).filter(|last| last.is_of(tab, epoch));
        let class = last.map(|last| last.class_of(act));
        // Before the element: no step runs on a payment page, whatever it names.
        if class == Some(ActClass::PaymentPage) {
            return Err(Stop::Payment);
        }
        let step = admit(last, tab, epoch, act)?;
        let action = last
            .map(|last| action_text(&last.seen, act))
            .unwrap_or_default();
        (step, class.ok_or(Stop::Changed)?, action)
    };
    let resolved = page.resolve(tab, epoch, &step).map_err(step_stop)?;
    Ok(Weighed {
        class: with_effect(class, resolved.effect),
        pinned: Pinned {
            tab: tab.to_owned(),
            epoch,
            read: step.read,
            target: act.target,
        },
        step,
        action,
        host: facts.url.as_deref().and_then(host_of).unwrap_or_default(),
    })
}

/// The element a step acts on, in the page's words, and the option it
/// chooses or the key it presses. Text to type is left out.
fn action_text(seen: &Readout, act: &Act) -> String {
    let name = seen
        .passages
        .iter()
        .find(|passage| passage.id == act.target)
        .map(|passage| one_line(&passage.text, ACTION_CHARS))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "(no name)".to_owned());
    match (&act.value, act.verb) {
        (_, Verb::Submit) => one_line(&format!("enter ({name})"), ACTION_CHARS),
        (Some(option), Verb::Select | Verb::Press) => {
            one_line(&format!("{option} ({name})"), ACTION_CHARS)
        }
        _ => name,
    }
}

/// What the handler does with `request` before the access rules decide. A
/// call that cannot be judged is plain: its run finds the same reason and
/// refuses, and never runs a step that needs a yes it was not given.
pub(crate) fn judge(request: &ToolRequest) -> Judged {
    let (Ok(app_id), Some(port)) = (app_of(request), crate::page_assist::page_port()) else {
        return Judged::Plain;
    };
    match agent_tab::tab_of(app_id) {
        Some(tab) if private_now().is_ok() => judge_on(&*port, &tab, request),
        _ => Judged::Plain,
    }
}

/// [`judge`] on the page `tab` shows through `page`.
pub(crate) fn judge_on(page: &dyn PagePort, tab: &str, request: &ToolRequest) -> Judged {
    let Ok(app_id) = app_of(request) else {
        return Judged::Plain;
    };
    let Ok(call) = parse(&request.name, &request.args) else {
        return Judged::Plain;
    };
    let Call::Act(act) = &call else {
        return Judged::Plain;
    };
    match weigh(page, app_id, tab, request.profile, act) {
        Ok(weighed) => match weighed.class {
            ActClass::Plain => Judged::Plain,
            ActClass::PaymentPage => Judged::Payment,
            ActClass::Outward(reason) => {
                let mut preview = describe(&call, &weighed.host);
                preview.rows.push(("Action".to_owned(), weighed.action));
                preview
                    .rows
                    .push(("Reason".to_owned(), reason.text().to_owned()));
                Judged::Ask(Box::new(Asked {
                    preview,
                    pinned: weighed.pinned,
                }))
            }
        },
        Err(Stop::Payment) => Judged::Payment,
        Err(_) => Judged::Plain,
    }
}

fn step_stop(failure: StepFailure) -> Stop {
    match failure {
        StepFailure::PageChanged => Stop::Changed,
        StepFailure::Unsuitable => Stop::Unsuitable,
        // A secret field, or a page the reader never works on.
        StepFailure::Refused => Stop::Protected,
        StepFailure::Failed => Stop::Unavailable,
    }
}

fn read_stop(failure: ReadFailure) -> Stop {
    match failure {
        ReadFailure::PageChanged => Stop::Changed,
        ReadFailure::NotReady | ReadFailure::Unavailable => Stop::Unavailable,
    }
}

/// What the shell knows of `tab`, if it is a normal tab of `profile`.
fn facts_of(page: &dyn PagePort, tab: &str, profile: ProfileId) -> Option<TabFacts> {
    page.facts(tab)
        .filter(|facts| !facts.private && facts.profile == profile)
}

/// Waits until `tab` shows a readable page other than the one of `before`.
async fn loaded(
    page: &dyn PagePort,
    tab: &str,
    profile: ProfileId,
    before: Option<u64>,
) -> Option<TabFacts> {
    let end = Instant::now() + LOAD_WAIT;
    loop {
        let facts = facts_of(page, tab, profile)
            .filter(|facts| !facts.loading && Some(facts.epoch) != before);
        if facts.is_some() || Instant::now() >= end {
            return facts;
        }
        tokio::time::sleep(LOAD_POLL).await;
    }
}

/// The password and code fields of `read`. A readout leaves them out, so they
/// are taken from the observation behind it: the name and the kind only, under
/// an id no ref can reach.
fn secret_fields(read: &PageRead) -> Vec<Passage> {
    use zephium_agentic::{SemanticRole, SemanticSensitivity};
    read.observation()
        .frames()
        .iter()
        .flat_map(|frame| frame.nodes())
        .filter_map(|node| {
            let field = matches!(
                node.role(),
                SemanticRole::Textbox
                    | SemanticRole::Searchbox
                    | SemanticRole::Spinbutton
                    | SemanticRole::Combobox
                    | SemanticRole::Listbox
            );
            let name = node.name().map(|name| name.as_str()).unwrap_or_default();
            let secret = node.sensitivity() == SemanticSensitivity::Secret;
            let kind = if node.role() == SemanticRole::Password {
                FieldKind::Password
            } else if field && secret {
                FieldKind::OneTimeCode
            } else {
                return None;
            };
            Some(Passage {
                id: 0,
                role: Role::Field(kind),
                text: name.to_owned(),
                verbatim: false,
                value: None,
                region: 0,
                href: None,
            })
        })
        .collect()
}

/// Reads the tab and makes the readout the one the app's refs mean.
async fn read_page(
    page: &dyn PagePort,
    app_id: &str,
    tab: &str,
    profile: ProfileId,
) -> Result<Readout, Stop> {
    let end = Instant::now() + LOAD_WAIT;
    let mut facts = loaded(page, tab, profile, None)
        .await
        .ok_or(Stop::Unavailable)?;
    // A page that has just loaded may not be readable yet.
    let readout = loop {
        match page.read(tab, facts.epoch).await {
            Ok(readout) => break readout,
            Err(ReadFailure::NotReady | ReadFailure::Unavailable) if Instant::now() < end => {}
            Err(failure) => return Err(read_stop(failure)),
        }
        tokio::time::sleep(READ_RETRY).await;
        if let Some(now) = facts_of(page, tab, profile).filter(|now| !now.loading) {
            facts = now;
        }
    };
    let mut last = LastRead::new(tab, &readout);
    if let Some(read) = ItemId::parse(tab).and_then(|item| planned_read(item, readout.read)) {
        last.card_field = read.has_card_field();
        last.embedded = if read.has_payment_frame() {
            Embedded::Payment
        } else if read.has_unread_frame() {
            Embedded::Unread
        } else {
            Embedded::None
        };
        last.seen.passages.extend(secret_fields(&read));
    }
    lock(&LAST).insert(app_id.to_owned(), last);
    Ok(readout)
}

/// Reads the tab once `wait` is over; false when its text never showed.
async fn read_when(
    page: &dyn PagePort,
    app_id: &str,
    tab: &str,
    profile: ProfileId,
    wait: Option<&Wait>,
) -> Result<(Readout, bool), Stop> {
    let Some(wait) = wait else {
        return Ok((read_page(page, app_id, tab, profile).await?, true));
    };
    let limit = Duration::from_secs(wait.seconds);
    if !wait.has_text() {
        tokio::time::sleep(limit).await;
        return Ok((read_page(page, app_id, tab, profile).await?, true));
    }
    let end = Instant::now() + limit;
    loop {
        let over = Instant::now() >= end;
        match read_page(page, app_id, tab, profile).await {
            Ok(readout) => {
                let found = wait.found(readout.passages.iter().map(|it| it.text.as_str()));
                if found || over {
                    return Ok((readout, found));
                }
            }
            // The page may be moving to the next one.
            Err(Stop::Changed | Stop::Unavailable) if !over => {}
            Err(stop) => return Err(stop),
        }
        tokio::time::sleep(WAIT_POLL).await;
    }
}

async fn open(
    page: &dyn PagePort,
    app_id: &str,
    profile: ProfileId,
    url: &str,
) -> Result<String, ToolRefusal> {
    let earlier =
        agent_tab::tab_of(app_id).and_then(|tab| page.facts(&tab).map(|facts| (tab, facts.epoch)));
    let tab = agent_tab::open_or_reuse(app_id, profile, url).await?;
    lock(&LAST).remove(app_id);
    let before = earlier.filter(|(old, _)| *old == tab).map(|(_, e)| e);
    agent_tab::while_held(app_id, async {
        let ready = loaded(page, &tab, profile, before).await.is_some();
        Ok(if ready {
            "The page is open in your tab. Use browse_read to read it."
        } else {
            "The address was sent to your tab, but the page is not ready yet. Use browse_read \
in a moment."
        }
        .to_owned())
    })
    .await
}

async fn scroll(
    page: &dyn PagePort,
    app_id: &str,
    tab: &str,
    profile: ProfileId,
    direction: Direction,
    amount: u64,
) -> Result<String, Stop> {
    let epoch = facts_of(page, tab, profile).ok_or(Stop::NoTab)?.epoch;
    let kept = lock(&LAST)
        .get(app_id)
        .filter(|last| last.is_of(tab, epoch))
        .map(|last| last.read);
    let (epoch, read) = match kept {
        Some(read) => (epoch, read),
        None => {
            let readout = read_page(page, app_id, tab, profile).await?;
            (readout.epoch, readout.read)
        }
    };
    let step = StepRequest {
        verb: Verb::Scroll,
        read,
        target: None,
        direction: Some(direction),
        value: None,
    };
    let mut moved = 0;
    while moved < amount {
        match page.act(tab, epoch, &step).await {
            Ok(()) => moved += 1,
            Err(StepFailure::Failed) => break,
            Err(failure) => return Err(step_stop(failure)),
        }
    }
    Ok(if moved == amount {
        format!("Scrolled {moved} screen(s).")
    } else {
        format!("Scrolled {moved} screen(s); the page did not move further.")
    })
}

/// What the app gets when the engine refused the step a new window: the address
/// to open with browse_open, when the refusal kept one.
fn refused_answer(url: Option<String>) -> String {
    match url {
        Some(url) => format!(
            "Nothing changed in your tab: this opens a new tab, which your tab cannot do. Open \
the address with browse_open: {url}"
        ),
        None => "Nothing changed in your tab: the page tried to open a new window, which your \
tab cannot do."
            .to_owned(),
    }
}

/// The refusal of a new window that `tab` left since `start`, when the step was
/// one that can open a window: a click, a press or a submit. The engine's note
/// may land a moment after the step returns, so it is looked for a few times.
/// The outer `None` means no refusal; the inner one means the refusal kept no
/// ordinary web address.
async fn new_window_since(tab: &str, verb: Verb, start: Instant) -> Option<Option<String>> {
    if !matches!(verb, Verb::Click | Verb::Press | Verb::Submit) {
        return None;
    }
    let item = ItemId::parse(tab)?;
    for look in 0..NEW_WINDOW_LOOKS {
        if look > 0 {
            tokio::time::sleep(NEW_WINDOW_WAIT).await;
        }
        if let Some(url) = refused_window::since(item, start) {
            return Some(url);
        }
    }
    None
}

async fn act(
    page: &dyn PagePort,
    app_id: &str,
    tab: &str,
    profile: ProfileId,
    act: &Act,
) -> Result<String, Stop> {
    let weighed = weigh(page, app_id, tab, profile, act)?;
    let yes = APPROVED.try_with(Pinned::clone).ok();
    allowed(weighed.class, &weighed.pinned, yes.as_ref())?;
    let start = Instant::now();
    let outcome = page.act(tab, weighed.pinned.epoch, &weighed.step).await;
    let refused = match &outcome {
        Ok(()) | Err(StepFailure::Failed) => {
            new_window_since(tab, weighed.step.verb, start).await
        }
        Err(_) => None,
    };
    if let Some(url) = refused {
        line(format_args!("mcp: browse_act result=new_window"));
        return Ok(refused_answer(url));
    }
    match outcome {
        Ok(()) => Ok("Done. Use browse_read to see the page now.".to_owned()),
        // The step may have run: saying it did not would invite a repeat.
        Err(StepFailure::Failed) => {
            line(format_args!("mcp: browse_act result=unconfirmed"));
            Ok(
                "The step was tried, but the page did not show the expected change. Use \
browse_read before you try again."
                    .to_owned(),
            )
        }
        Err(failure) => Err(step_stop(failure)),
    }
}

/// The app a request came from: its conversation is `mcp-<app id>`.
fn app_of(request: &ToolRequest) -> Result<&str, ToolRefusal> {
    request
        .conversation
        .strip_prefix("mcp-")
        .filter(|app_id| !app_id.is_empty())
        .ok_or(ToolRefusal::NotFound)
}

/// Writes the outcome of a call on the tab and closes its reason.
fn settled(name: &str, result: Result<String, Stop>) -> Result<String, ToolRefusal> {
    let code = result.as_ref().map_or_else(|stop| stop.code(), |_| "ok");
    line(format_args!("mcp: browse tool={name} result={code}"));
    result.map_err(Stop::refusal)
}

async fn run_call(request: &ToolRequest) -> Result<String, ToolRefusal> {
    let call = parse(&request.name, &request.args)?;
    private_now()?;
    let app_id = app_of(request)?;
    let profile = request.profile;
    let port: Arc<dyn PagePort> =
        crate::page_assist::page_port().ok_or(ToolRefusal::Unavailable)?;
    let page = &*port;
    if let Call::Open { url } = &call {
        return open(page, app_id, profile, url).await;
    }
    let Some(tab) = agent_tab::tab_of(app_id) else {
        return settled(&request.name, Err(Stop::NoTab));
    };
    agent_tab::while_held(app_id, run_on(page, &tab, request)).await
}

/// A call other than `browse_open` on the page `tab` shows through `page`.
pub(crate) async fn run_on(
    page: &dyn PagePort,
    tab: &str,
    request: &ToolRequest,
) -> Result<String, ToolRefusal> {
    let app_id = app_of(request)?;
    let profile = request.profile;
    let result = match &parse(&request.name, &request.args)? {
        Call::Scroll { direction, amount } => {
            scroll(page, app_id, tab, profile, *direction, *amount).await
        }
        Call::Act(step) => act(page, app_id, tab, profile, step).await,
        Call::Read { wait } => read_when(page, app_id, tab, profile, wait.as_ref())
            .await
            .map(|(readout, shown)| {
                let mut text = render_with(&readout, ref_line);
                if !shown {
                    text.push_str("\n(The text did not appear while waiting.)");
                }
                text
            }),
        Call::Open { .. } => return Err(ToolRefusal::Invalid),
    };
    settled(&request.name, result)
}

/// What the person sees: the action and the site, never typed text.
fn describe(call: &Call, host: &str) -> ToolPreview {
    let label = match call {
        Call::Open { .. } => "Open a page in the app's tab",
        Call::Read { .. } => "Read the page in the app's tab",
        Call::Scroll { .. } => "Scroll the page in the app's tab",
        Call::Act(Act {
            verb: Verb::Click, ..
        }) => "Click in the app's tab",
        Call::Act(Act {
            verb: Verb::Fill, ..
        }) => "Type in the app's tab",
        Call::Act(Act {
            verb: Verb::Submit | Verb::Press,
            ..
        }) => "Press a key in the app's tab",
        Call::Act(_) => "Choose an option in the app's tab",
    };
    ToolPreview {
        label: label.to_owned(),
        rows: vec![("Site".to_owned(), one_line(host, HOST_CHARS))],
        body: None,
        // Opening a page and each click, typing, choice or key changes something; a
        // read and a scroll do not.
        items: u32::from(matches!(call, Call::Open { .. } | Call::Act(_))),
    }
}

fn host_of(url: &str) -> Option<String> {
    tauri::Url::parse(url).ok()?.host_str().map(str::to_owned)
}

fn preview_call(request: &ToolRequest) -> Result<ToolPreview, ToolRefusal> {
    let call = parse(&request.name, &request.args)?;
    private_now()?;
    let host = match &call {
        Call::Open { url } => host_of(url).ok_or(ToolRefusal::Invalid)?,
        _ => {
            let tab = agent_tab::tab_of(app_of(request)?).ok_or(ToolRefusal::NotFound)?;
            let port = crate::page_assist::page_port().ok_or(ToolRefusal::Unavailable)?;
            facts_of(&*port, &tab, request.profile)
                .and_then(|facts| facts.url)
                .as_deref()
                .and_then(host_of)
                .unwrap_or_default()
        }
    };
    Ok(describe(&call, &host))
}

fn spec(name: &str, description: &str, properties: Value, required: Value, risk: Risk) -> ToolSpec {
    ToolSpec {
        def: WorkModelTool {
            name: name.to_owned(),
            description: description.to_owned(),
            schema: json!({
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            }),
            strict: false,
        },
        source: Source::Browser,
        risk,
    }
}

/// The keys `browse_type` presses.
fn key_names() -> Vec<&'static str> {
    std::iter::once("enter")
        .chain(Key::ALL.into_iter().map(Key::name))
        .collect()
}

fn tool_specs() -> Vec<ToolSpec> {
    let reference = json!({
        "type": "string",
        "maxLength": MAX_REF_CHARS,
        "description": "The element's ref from your last browse_read, such as e12."
    });
    vec![
        spec(
            OPEN,
            "Open a web address in your own tab, which the person can see and stop. Later calls \
reuse that tab.",
            json!({"url": {
                "type": "string",
                "maxLength": MAX_URL_CHARS,
                "description": "A full http or https address."
            }}),
            json!(["url"]),
            Risk::Change,
        ),
        spec(
            READ,
            "Read the page in your tab as text. Links, buttons and form fields start with a ref \
such as e12 for browse_click, browse_type and browse_select. Form values are never included. It \
covers the part of the page in view, and some of the main text below it; use browse_scroll and \
read again for the rest. For a page that is still loading, give wait_text (it reads as soon as \
that text is there) or wait_seconds. If nothing is found: Open a page with browse_open first.",
            json!({
                "wait_text": {"type": "string", "maxLength": MAX_VALUE_CHARS},
                "wait_seconds": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": MAX_WAIT_SECONDS,
                    "description": "Longest wait; 15 if only wait_text is given."
                }
            }),
            json!([]),
            Risk::ReadPrivate,
        ),
        spec(
            SCROLL,
            "Scroll the page in your tab by whole screens. If nothing is found: Open a page with \
browse_open first.",
            json!({
                "direction": {"type": "string", "enum": ["up", "down"]},
                "amount": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": MAX_SCROLL,
                    "description": "Screens to move; 1 if left out."
                }
            }),
            json!(["direction"]),
            Risk::Read,
        ),
        spec(
            CLICK,
            "Click a link, button or checkbox of the page in your tab. If the call is not valid, \
the page changed; read it again. A click that may submit, sign in, buy, send, delete or save \
something waits for the person's approval. Payment pages are left to the person, and so is \
picking a file: ask them to press the file field.",
            json!({"ref": reference}),
            json!(["ref"]),
            Risk::Change,
        ),
        spec(
            TYPE,
            "Replace the text of a field of the page in your tab, or press one key in a field, list, \
menu or slider: give text or key. A date field takes 2027-01-15, a time field 09:30, a slider a \
number in its range (or a key when that is not valid). Enter submits \
and may wait for the person's approval. Zephium never types passwords, \
card numbers or codes. If the call is not valid for another field, the page changed; read it again.",
            json!({
                "ref": reference,
                "text": {"type": "string", "maxLength": MAX_TEXT_CHARS},
                "key": {"type": "string", "enum": key_names()}
            }),
            json!(["ref"]),
            Risk::Change,
        ),
        spec(
            SELECT,
            "Choose an option of a drop-down of the page in your tab. If the call is not valid, \
the page changed or has no such option; read it again.",
            json!({
                "ref": reference,
                "option": {
                    "type": "string",
                    "maxLength": MAX_OPTION_CHARS,
                    "description": "The option's visible text."
                }
            }),
            json!(["ref", "option"]),
            Risk::Change,
        ),
    ]
}

impl AppTools for McpBrowseActTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move { preview_call(request) })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            run_call(request).await.map(|content| ToolOutput {
                content,
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_work_composition::page_assist::port::{
        Glow, Outline, Pick, PickFailure, ResolvedStep,
    };

    fn passage(id: u16, role: Role, text: &str) -> Passage {
        Passage {
            id,
            role,
            text: text.to_owned(),
            verbatim: false,
            value: Some("secret-value".to_owned()),
            region: 0,
            href: None,
        }
    }

    fn page() -> Readout {
        let mut link = passage(3, Role::Link { same_site: false }, "Elsewhere");
        link.href = Some("https://other.example/?token=1".to_owned());
        Readout {
            epoch: 7,
            read: 40,
            title: Some("Shop".to_owned()),
            passages: vec![
                passage(1, Role::Heading(1), "Welcome"),
                passage(2, Role::Button, "More"),
                link,
                passage(4, Role::Field(FieldKind::Text), "Name"),
                passage(5, Role::Field(FieldKind::Password), "Password"),
                passage(6, Role::Field(FieldKind::Card), "Card"),
                passage(7, Role::Field(FieldKind::OneTimeCode), "Code"),
                passage(8, Role::Select, "Size"),
                passage(9, Role::Checkbox { checked: false }, "Gift"),
                passage(10, Role::Link { same_site: false }, "Write to us"),
                passage(11, Role::Field(FieldKind::File), "no file chosen; Photo"),
                passage(12, Role::Slider, "Volume"),
            ],
        }
    }

    fn step(verb: Verb, target: u16) -> Act {
        Act {
            verb,
            target,
            value: (verb != Verb::Click).then(|| "x".to_owned()),
        }
    }

    fn admitted(verb: Verb, target: u16) -> Result<StepRequest, Stop> {
        admit(
            Some(&LastRead::new("t1", &page())),
            "t1",
            7,
            &step(verb, target),
        )
    }

    /// A page that is not ready for its first `waits` reads.
    struct SlowPage {
        waits: Mutex<u32>,
        /// Readouts that still lack the late content.
        early: Mutex<u32>,
    }

    impl PagePort for SlowPage {
        fn supported(&self) -> bool {
            true
        }

        fn facts(&self, _tab: &str) -> Option<TabFacts> {
            Some(TabFacts {
                profile: ProfileId::from(1),
                space: None,
                url: None,
                title: None,
                private: false,
                viewer: false,
                loading: false,
                epoch: 7,
            })
        }

        fn read<'a>(
            &'a self,
            _tab: &'a str,
            _epoch: u64,
        ) -> BoxFuture<'a, Result<Readout, ReadFailure>> {
            let mut waits = lock(&self.waits);
            let result = if *waits == 0 {
                let mut early = lock(&self.early);
                let mut readout = page();
                if *early > 0 {
                    *early -= 1;
                    readout.passages.retain(|it| it.id != 2);
                }
                Ok(readout)
            } else {
                *waits -= 1;
                Err(ReadFailure::NotReady)
            };
            Box::pin(async move { result })
        }

        // Reading uses none of the rest.
        fn resolve(
            &self,
            _tab: &str,
            _epoch: u64,
            _step: &StepRequest,
        ) -> Result<ResolvedStep, StepFailure> {
            unimplemented!()
        }

        fn act<'a>(
            &'a self,
            _tab: &'a str,
            _epoch: u64,
            _step: &'a StepRequest,
        ) -> BoxFuture<'a, Result<(), StepFailure>> {
            unimplemented!()
        }

        fn outline<'a>(
            &'a self,
            _tab: &'a str,
            _epoch: u64,
        ) -> BoxFuture<'a, Result<Outline, ReadFailure>> {
            unimplemented!()
        }

        fn selection<'a>(&'a self, _tab: &'a str, _epoch: u64) -> BoxFuture<'a, Option<String>> {
            unimplemented!()
        }

        fn highlight(&self, _tab: &str, _epoch: u64, _text: &str) -> bool {
            unimplemented!()
        }

        fn apply_styles(&self, _profile: &ProfileId, _site: &str, _css: &str) {
            unimplemented!()
        }

        fn marks<'a>(
            &'a self,
            _tab: &'a str,
            _epoch: u64,
            _read: u64,
            _marks: Vec<(u8, u16)>,
        ) -> BoxFuture<'a, Vec<u8>> {
            unimplemented!()
        }

        fn mark_focus(&self, _tab: &str, _epoch: u64, _n: Option<u8>, _scroll: bool) {
            unimplemented!()
        }

        fn marks_clear(&self, _tab: &str) {
            unimplemented!()
        }

        fn pick<'a>(
            &'a self,
            _tab: &'a str,
            _epoch: u64,
        ) -> BoxFuture<'a, Result<Pick, PickFailure>> {
            unimplemented!()
        }

        fn pick_read<'a>(
            &'a self,
            _tab: &'a str,
            _epoch: u64,
            _pick: u64,
        ) -> BoxFuture<'a, Option<Pick>> {
            unimplemented!()
        }

        fn pick_clear(&self, _tab: &str, _pick: u64) {
            unimplemented!()
        }

        fn pick_cancel(&self, _tab: &str) {
            unimplemented!()
        }

        fn glow(&self, _tab: &str, _glow: Glow) {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn a_page_not_ready_is_read_again() {
        let slow = SlowPage {
            waits: Mutex::new(2),
            early: Mutex::new(0),
        };
        let readout = read_page(&slow, "slow-app", "t1", ProfileId::from(1)).await;
        assert_eq!(readout.expect("readout").read, 40);
        assert_eq!(*lock(&slow.waits), 0);
    }

    #[tokio::test]
    async fn a_wait_ends_on_the_look_that_has_the_text() {
        let late = SlowPage {
            waits: Mutex::new(0),
            early: Mutex::new(2),
        };
        let wait = Wait::new(Some("more"), None);
        let (readout, shown) =
            read_when(&late, "late-app", "t1", ProfileId::from(1), wait.as_ref())
                .await
                .expect("readout");
        assert!(shown && readout.passages.iter().any(|it| it.id == 2));
        assert_eq!(*lock(&late.early), 0);
        let never = Wait::new(Some("not on this page"), Some(1));
        let (_, shown) = read_when(&late, "late-app", "t1", ProfileId::from(1), never.as_ref())
            .await
            .expect("readout");
        assert!(!shown);
    }

    #[test]
    fn arguments_outside_the_schema_are_refused() {
        for (name, args) in [
            (OPEN, json!({})),
            (
                OPEN,
                json!({"url": format!("https://a.example/{}", "a".repeat(MAX_URL_CHARS))}),
            ),
            (OPEN, json!({"url": "https://a.example", "tab": "t1"})),
            (READ, json!({"tab": "t1"})),
            (READ, json!([])),
            (READ, json!({"wait_seconds": 16})),
            (READ, json!({"wait_seconds": "3"})),
            (READ, json!({"wait_text": ""})),
            (SCROLL, json!({})),
            (SCROLL, json!({"direction": "left"})),
            (SCROLL, json!({"direction": "up", "amount": 0})),
            (SCROLL, json!({"direction": "up", "amount": 11})),
            (SCROLL, json!({"direction": "up", "amount": "2"})),
            (CLICK, json!({})),
            (CLICK, json!({"ref": 12})),
            (CLICK, json!({"ref": "e12", "text": "x"})),
            (TYPE, json!({"ref": "e1"})),
            (TYPE, json!({"ref": "e1", "text": "x".repeat(2001)})),
            (SELECT, json!({"ref": "e1", "option": "x".repeat(201)})),
            (SELECT, json!({"ref": "e1", "option": ""})),
            (TYPE, json!({"ref": "e1", "text": "x", "key": "down"})),
            (TYPE, json!({"key": "enter"})),
            (TYPE, json!({"ref": "e1", "key": "delete"})),
            (TYPE, json!({"ref": "e1", "key": "ctrl+a"})),
        ] {
            assert_eq!(parse(name, &args), Err(ToolRefusal::Invalid), "{name}");
        }
        assert_eq!(
            parse("browse_submit", &json!({})),
            Err(ToolRefusal::NotFound)
        );
    }

    #[test]
    fn arguments_inside_the_schema_are_taken() {
        assert_eq!(parse(READ, &json!({})), Ok(Call::Read { wait: None }));
        assert_eq!(
            parse(READ, &json!({"wait_seconds": 15})),
            Ok(Call::Read {
                wait: Wait::new(None, Some(15))
            })
        );
        assert_eq!(
            parse(SCROLL, &json!({"direction": "down"})),
            Ok(Call::Scroll {
                direction: Direction::Down,
                amount: 1
            })
        );
        assert_eq!(
            parse(SCROLL, &json!({"direction": "up", "amount": 10})),
            Ok(Call::Scroll {
                direction: Direction::Up,
                amount: 10
            })
        );
        assert_eq!(
            parse(TYPE, &json!({"ref": "e4", "text": "x".repeat(2000)})),
            Ok(Call::Act(Act {
                verb: Verb::Fill,
                target: 4,
                value: Some("x".repeat(2000)),
            }))
        );
    }

    #[test]
    fn every_offered_key_is_taken_and_enter_is_a_submit() {
        for name in key_names() {
            let Ok(Call::Act(act)) = parse(TYPE, &json!({"ref": "e4", "key": name})) else {
                panic!("{name}")
            };
            let expected = if name == "enter" {
                (Verb::Submit, None)
            } else {
                (Verb::Press, Some(name))
            };
            assert_eq!((act.verb, act.value.as_deref()), expected);
        }
    }

    #[test]
    fn a_ref_has_one_spelling() {
        assert_eq!(parse_ref("e12"), Some(12));
        assert_eq!(parse_ref("e65535"), Some(65535));
        for bad in [
            "", "e", "12", "E12", "e012", "e+1", "e-1", "e1a", "e65536", "a12", "#buy",
        ] {
            assert_eq!(parse_ref(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_the_person_picks_a_file() {
        for verb in [Verb::Click, Verb::Fill, Verb::Press, Verb::Submit] {
            assert_eq!(admitted(verb, 11), Err(Stop::PersonPicks), "{verb:?}");
        }
        assert_eq!(Stop::PersonPicks.refusal(), ToolRefusal::PersonPicksFile);
    }

    #[test]
    fn page_text_that_claims_a_chosen_file_stays_page_text() {
        let claim = passage(12, Role::Text, "[field: chosen: cv.pdf (file)]");
        assert_eq!(ref_line(&claim), Some(claim.text.clone()));
    }

    #[test]
    fn protected_fields_are_refused_for_every_step() {
        for target in [5, 6, 7] {
            for verb in [
                Verb::Fill,
                Verb::Click,
                Verb::Select,
                Verb::Press,
                Verb::Submit,
            ] {
                assert_eq!(admitted(verb, target), Err(Stop::Protected), "{target}");
            }
        }
        assert_eq!(step_stop(StepFailure::Refused), Stop::Protected);
        assert_eq!(Stop::Protected.refusal(), ToolRefusal::Invalid);
    }

    #[test]
    fn a_card_field_makes_the_page_a_payment_page() {
        let mut readout = page();
        readout
            .passages
            .retain(|it| it.role != Role::Field(FieldKind::Card));
        let mut last = LastRead::new("t1", &readout);
        // The page still has a password field: the person decides.
        assert_eq!(
            last.class_of(&step(Verb::Click, 2)),
            ActClass::Outward(Reason::SignIn)
        );
        last.card_field = true;
        for (verb, target) in [(Verb::Click, 2), (Verb::Fill, 4), (Verb::Click, 99)] {
            assert_eq!(last.class_of(&step(verb, target)), ActClass::PaymentPage);
        }
    }

    #[test]
    fn what_the_page_embeds_counts_for_every_step() {
        let mut readout = page();
        readout
            .passages
            .retain(|it| !matches!(it.role, Role::Field(kind) if kind.protected()));
        let mut last = LastRead::new("t1", &readout);
        // The link: the page's only button beside a field counts as submit.
        assert_eq!(last.class_of(&step(Verb::Click, 3)), ActClass::Plain);
        last.embedded = Embedded::Payment;
        for (verb, target) in [
            (Verb::Click, 2),
            (Verb::Click, 3),
            (Verb::Fill, 4),
            (Verb::Click, 99),
        ] {
            assert_eq!(last.class_of(&step(verb, target)), ActClass::PaymentPage);
        }
    }

    #[test]
    fn a_ref_of_another_page_is_stale() {
        let last = LastRead::new("t1", &page());
        let click = step(Verb::Click, 2);
        assert_eq!(admit(Some(&last), "t1", 8, &click), Err(Stop::Changed));
        assert_eq!(admit(Some(&last), "t2", 7, &click), Err(Stop::Changed));
        assert_eq!(admit(None, "t1", 7, &click), Err(Stop::Changed));
        assert_eq!(Stop::Changed.refusal(), ToolRefusal::Invalid);
        assert_eq!(Stop::NoTab.refusal(), ToolRefusal::NotFound);
    }

    #[test]
    fn refs_name_only_elements_of_the_last_readout() {
        let request = admitted(Verb::Click, 2).expect("button");
        assert_eq!((request.read, request.target), (40, Some(2)));
        // A heading has no ref, and 99 was never read.
        for target in [1, 99] {
            assert_eq!(admitted(Verb::Click, target), Err(Stop::Unsuitable));
        }
        let mut next = page();
        next.passages.retain(|passage| passage.id != 2);
        assert_eq!(
            admit(
                Some(&LastRead::new("t1", &next)),
                "t1",
                7,
                &step(Verb::Click, 2)
            ),
            Err(Stop::Unsuitable)
        );
    }

    #[test]
    fn a_step_must_fit_its_element() {
        for (verb, target) in [
            (Verb::Click, 3),
            (Verb::Click, 9),
            (Verb::Fill, 4),
            (Verb::Fill, 8),
            (Verb::Fill, 12),
            (Verb::Press, 12),
            (Verb::Select, 8),
            (Verb::Submit, 4),
            (Verb::Press, 4),
            (Verb::Press, 8),
        ] {
            assert!(admitted(verb, target).is_ok(), "{verb:?} {target}");
        }
        for (verb, target) in [
            (Verb::Click, 4),
            (Verb::Click, 10),
            (Verb::Fill, 2),
            (Verb::Select, 4),
            (Verb::Submit, 2),
            (Verb::Submit, 3),
            (Verb::Press, 3),
            (Verb::Click, 12),
            (Verb::Submit, 12),
            (Verb::Select, 12),
        ] {
            assert_eq!(admitted(verb, target), Err(Stop::Unsuitable), "{verb:?}");
        }
    }

    #[test]
    fn a_commit_never_runs_without_the_person() {
        let here = Pinned {
            tab: "t1".to_owned(),
            epoch: 7,
            read: 40,
            target: 2,
        };
        for effect in [StepEffect::Read, StepEffect::Draft] {
            let class = with_effect(ActClass::Plain, effect);
            assert_eq!(allowed(class, &here, None), Ok(()));
        }
        for (category, reason) in [
            (WorkConfirmCategoryV1::Purchase, Reason::Purchase),
            (WorkConfirmCategoryV1::Communication, Reason::Submit),
            (WorkConfirmCategoryV1::Save, Reason::Submit),
        ] {
            let class = with_effect(ActClass::Plain, StepEffect::Commit(category));
            assert_eq!(class, ActClass::Outward(reason));
            assert_eq!(allowed(class, &here, None), Err(Stop::NeedsPerson));
            assert_eq!(allowed(class, &here, Some(&here)), Ok(()));
            // A yes for the same ref of an earlier readout.
            let earlier = Pinned {
                read: 39,
                ..here.clone()
            };
            assert_eq!(allowed(class, &here, Some(&earlier)), Err(Stop::Changed));
        }
        let harmless = with_effect(ActClass::Outward(Reason::SignIn), StepEffect::Read);
        assert_eq!(harmless, ActClass::Outward(Reason::SignIn));
        assert_eq!(
            allowed(ActClass::PaymentPage, &here, Some(&here)),
            Err(Stop::Payment)
        );
    }

    #[test]
    fn the_card_names_the_element_and_never_the_typed_text() {
        let mut seen = page();
        seen.passages[1].text = format!("Place\norder {}", "x".repeat(200));
        let text = action_text(&seen, &step(Verb::Click, 2));
        assert!(text.starts_with("Place order x"));
        assert_eq!(text.chars().count(), ACTION_CHARS);
        let mut typed = step(Verb::Fill, 4);
        typed.value = Some("private words".to_owned());
        assert_eq!(action_text(&seen, &typed), "Name");
        assert_eq!(action_text(&seen, &step(Verb::Select, 8)), "x (Size)");
    }

    #[test]
    fn a_kept_readout_holds_no_values() {
        let last = LastRead::new("t1", &page());
        assert!(!format!("{last:?}").contains("secret-value"));
    }

    #[test]
    fn the_readout_carries_refs_and_no_values() {
        let text = render_with(&page(), ref_line);
        assert_eq!(
            text,
            "Title: Shop\n# Welcome\ne2 [button: More]\ne3 [link: Elsewhere]\n\
e4 [field: Name (text)]\ne5 [field: Password (password)]\ne6 [field: Card (card)]\n\
e7 [field: Code (one-time code)]\ne8 [select: Size]\ne9 [checkbox: Gift (unchecked)]\n\
e10 [link: Write to us]\n\
e11 [field: no file chosen; Photo (file)]\n\
e12 [slider: Volume]"
        );
        assert!(!text.contains("secret-value") && !text.contains("other.example"));
    }

    #[test]
    fn a_preview_never_shows_typed_text() {
        let call = parse(TYPE, &json!({"ref": "e4", "text": "private words"})).expect("call");
        let preview = describe(&call, "a.example");
        assert_eq!(preview.label, "Type in the app's tab");
        assert_eq!(preview.rows, [("Site".to_owned(), "a.example".to_owned())]);
        assert!(!format!("{preview:?}").contains("private words"));
    }

    #[test]
    fn a_change_counts_one_and_a_read_or_scroll_counts_none() {
        for (tool, args) in [
            (OPEN, json!({"url": "https://a.example/"})),
            (CLICK, json!({"ref": "e4"})),
            (TYPE, json!({"ref": "e4", "text": "x"})),
            (SELECT, json!({"ref": "e4", "option": "Red"})),
            (TYPE, json!({"ref": "e4", "key": "down"})),
            (READ, json!({})),
            (SCROLL, json!({"direction": "down"})),
        ] {
            let risk = tool_specs()
                .into_iter()
                .find(|spec| spec.def.name == tool)
                .expect("the tool")
                .risk;
            let call = parse(tool, &args).expect("call");
            let preview = describe(&call, "a.example");
            assert_eq!(preview.items, u32::from(!risk.is_look()), "{tool}");
        }
    }

    #[test]
    fn the_specs_are_closed_and_classed_as_the_design_says() {
        let specs = tool_specs();
        let classes: Vec<(&str, Risk)> = specs
            .iter()
            .map(|tool| (tool.def.name.as_str(), tool.risk))
            .collect();
        assert_eq!(
            classes,
            [
                (OPEN, Risk::Change),
                (READ, Risk::ReadPrivate),
                (SCROLL, Risk::Read),
                (CLICK, Risk::Change),
                (TYPE, Risk::Change),
                (SELECT, Risk::Change),
            ]
        );
        for tool in &specs {
            assert_eq!(tool.source, Source::Browser);
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
            assert!(tool.def.schema["properties"].get("tab").is_none());
        }
    }

    #[test]
    fn a_refused_new_window_is_never_reported_as_done() {
        let with = refused_answer(Some("https://other.example/next".to_owned()));
        assert!(with.contains("browse_open") && with.contains("https://other.example/next"));
        assert!(!with.contains("Done"));
        let without = refused_answer(None);
        assert!(without.contains("new window"));
        assert!(!without.contains("Done"));
    }
}
