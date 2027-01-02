//! Runs app tools through the permission decision. This is the one place every
//! Zephium-app tool call passes: preview, Rust's permission rules, a card the
//! person can allow or decline, the run with the very arguments that were
//! previewed, and a result framed as untrusted data. No adapter can skip a
//! step, and the frame never decides (`docs/fork-ask-zephium.md`, D6 and D9).

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde_json::Value;
use zephium_core::work::model::WorkModelToolCall;
use zephium_ipc::page_assist::*;
use zephium_mcp::server::limits::Amount;
use zephium_page_assist::lookups::{Entry, STOPPED};
use zephium_page_assist::prompt;
use zephium_page_assist::text;

use super::agent::{decision, Reply, Text, ToolOutcome, NOT_SHOWN};
use super::app_groups::{self, Resolved, Row};
use super::app_tools::{
    self, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use super::permission::{self, ApprovalError, ApprovalStore, Ask, Verdict};
use super::undo::{PartedRun, UndoAction};
use super::PageAssist;

/// What the model is told when the person says no.
const NOT_ALLOWED: &str = "The person did not allow this.";

fn source_of(source: Source) -> PageAssistToolSourceV1 {
    match source {
        Source::Browser => PageAssistToolSourceV1::Browser,
        Source::Pdf => PageAssistToolSourceV1::Pdf,
        Source::Mail => PageAssistToolSourceV1::Mail,
        Source::Calendar => PageAssistToolSourceV1::Calendar,
        Source::Notes => PageAssistToolSourceV1::Notes,
        Source::Tasks => PageAssistToolSourceV1::Tasks,
        Source::Bookmarks => PageAssistToolSourceV1::Bookmarks,
        Source::History => PageAssistToolSourceV1::History,
        Source::Downloads => PageAssistToolSourceV1::Downloads,
        Source::Settings => PageAssistToolSourceV1::Settings,
        Source::Sandbox => PageAssistToolSourceV1::Sandbox,
    }
}

fn risk_of(risk: Risk) -> PageAssistRiskV1 {
    match risk {
        Risk::Read => PageAssistRiskV1::Read,
        Risk::ReadPrivate => PageAssistRiskV1::ReadPrivate,
        Risk::Change => PageAssistRiskV1::Change,
        Risk::Destructive => PageAssistRiskV1::Destructive,
        Risk::Outward => PageAssistRiskV1::Outward,
    }
}

/// Text with every control character removed except a line break and a tab.
fn tidy(value: &str) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
        .collect()
}

/// The card of a call within the contract's bounds. A card that still is not
/// valid is refused.
fn card(
    spec: &ToolSpec,
    preview: Option<&ToolPreview>,
    state: PageAssistToolStateV1,
) -> Option<PageAssistToolV1> {
    let label = match preview {
        Some(preview) => preview.label.as_str(),
        None => "",
    };
    let label = if label.trim().is_empty() {
        spec.def.name.replace('_', " ")
    } else {
        label.to_owned()
    };
    let rows = preview.map_or_else(Vec::new, |preview| {
        preview
            .rows
            .iter()
            .take(app_tools::MAX_PREVIEW_ROWS)
            .map(|(name, value)| PageAssistPreviewRowV1 {
                label: text::bounded(&text::clean(name), 40),
                value: tidy(&value.chars().take(2_000).collect::<String>()),
            })
            .collect()
    });
    let body = preview
        .and_then(|preview| preview.body.as_deref())
        .map(|body| app_tools::cut(&tidy(body), app_tools::MAX_RESULT_BYTES));
    let tool = PageAssistToolV1 {
        name: spec.def.name.clone(),
        source: source_of(spec.source),
        risk: risk_of(spec.risk),
        label: text::bounded(&text::clean(&label), app_tools::MAX_PREVIEW_LABEL_CHARS),
        rows,
        body,
        state,
        reason: None,
    };
    tool.is_valid().then_some(tool)
}

fn log(reply: &Reply, spec: &ToolSpec, verdict: &str, ok: bool, refusal: Option<ToolRefusal>) {
    // Names and categories only: never an argument or a result.
    let reason = refusal.map_or_else(String::new, |refusal| {
        format!(" reason={}", refusal.reason_code())
    });
    reply.note(format_args!(
        "app_tool name={} verdict={verdict} ok={ok}{reason}",
        spec.def.name
    ));
}

/// The label-only card of a call that did not work, with why.
fn failed_card(spec: &ToolSpec, refusal: ToolRefusal) -> Option<PageAssistBlockV1> {
    card(spec, None, PageAssistToolStateV1::Failed).map(|mut tool| {
        tool.reason = Some(refusal.reason_code().to_owned());
        PageAssistBlockV1::Tool { tool }
    })
}

/// The entry a call leaves in the chat's memory. `None` for a tool that reads
/// the page in front (`page_*`): which page that is changes with every click.
fn entry(
    service: &PageAssist,
    reply: u32,
    app: &str,
    spec: &ToolSpec,
    request: &ToolRequest,
    text: String,
) -> Option<Entry> {
    let change = !matches!(spec.risk, Risk::Read | Risk::ReadPrivate);
    if !change && spec.def.name.starts_with("page_") {
        return None;
    }
    Some(Entry {
        reply,
        app: app.to_owned(),
        tool: spec.def.name.clone(),
        args: request.args.to_string(),
        source: source_of(spec.source),
        change,
        at_ms: service.ports().clock.now_ms(),
        text,
        outdated: false,
        undone: false,
    })
}

/// `text` with how many things a call changed before it ended early.
fn with_done(text: &str, done: usize) -> String {
    match done {
        0 => text.to_owned(),
        done => format!("{text}\nDone before that: {done}"),
    }
}

/// The row of a stopped card: how many things were changed before the stop.
const DONE_ROW: &str = "Done";

/// What a stopped run needs to write its card, also after its reply has ended.
struct Ending {
    service: PageAssist,
    conversation: String,
    reply: u32,
    /// The AI app that made the call; the chat may have moved to another one.
    app: String,
    block: u16,
    spec: ToolSpec,
    preview: ToolPreview,
    request: ToolRequest,
    /// A yes to the total already started a new hour, so nothing is added.
    over_limit: bool,
}

type RunResult = Result<ToolOutput, ToolRefusal>;

impl Ending {
    /// Writes the card of the stopped run: failed, how much was done, and the
    /// Undo when something can be put back. `result` is there when the run
    /// ended with its last part.
    fn write(self, result: Option<RunResult>) {
        let done = self.request.done.load(Ordering::Relaxed);
        if done > 0 && !self.over_limit {
            self.service
                .amounts()
                .done(&self.conversation, done, Instant::now());
        }
        let (text, answered) = match &result {
            Some(Ok(output)) => (output.content.clone(), true),
            Some(Err(refusal)) => (with_done(&refusal.message(), done), false),
            None => (with_done(STOPPED, done), false),
        };
        // Its text is remembered, so the chat has read Mail.
        if answered && self.spec.source == Source::Mail {
            self.service.note_mail_read(&self.conversation);
        }
        let kept = entry(
            &self.service,
            self.reply,
            &self.app,
            &self.spec,
            &self.request,
            text,
        )
        // A look that failed found nothing to keep.
        .filter(|kept| kept.change || !matches!(result, Some(Err(_))));
        let undo_id = result
            .and_then(Result::ok)
            .and_then(|output| output.undo)
            .or_else(|| super::undo::mail_undo(&self.request.changed))
            .and_then(|action| self.service.record_undo(&self.conversation, action));
        if let Some(kept) = kept {
            self.service
                .remember(&self.conversation, kept, !answered, undo_id.as_deref());
        }
        let mut preview = self.preview;
        preview.rows.truncate(app_tools::MAX_PREVIEW_ROWS - 2);
        // A tool that does not count what it did claims no number.
        let counts = self.spec.source == Source::Mail
            && preview.items > 0
            && super::undo::counts_messages(&self.request.args);
        if done > 0 || counts {
            preview.rows.push((DONE_ROW.to_owned(), done.to_string()));
        }
        let state = PageAssistToolStateV1::Failed;
        if let Some(mut tool) =
            card(&self.spec, Some(&preview), state).or_else(|| card(&self.spec, None, state))
        {
            if let Some(id) = undo_id {
                tool.rows.push(PageAssistPreviewRowV1 {
                    label: UNDO_ROW.to_owned(),
                    value: id,
                });
            }
            self.service.apply(
                &self.conversation,
                self.reply,
                PageAssistEventV1::Block {
                    block: self.block,
                    value: PageAssistBlockV1::Tool { tool },
                },
            );
        }
        self.service.ports().diagnostics.note(format_args!(
            "assist: conversation={} reply={} app_tool name={} verdict=stopped ok=false done={done}",
            self.conversation, self.reply, self.spec.def.name
        ));
    }
}

/// Holds a tool's run. Dropped before the run ended, the run was stopped: the
/// part that runs is waited for outside of the drop, then the card is written.
struct Stoppable {
    run: Option<(PartedRun<'static, RunResult>, Ending)>,
}

impl Stoppable {
    async fn finish(mut self) -> RunResult {
        let result = match self.run.as_mut() {
            Some((run, _)) => run.finish().await,
            None => Err(ToolRefusal::Unavailable),
        };
        self.run = None;
        result
    }
}

impl Drop for Stoppable {
    fn drop(&mut self) {
        let Some((mut run, ending)) = self.run.take() else {
            return;
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) if run.in_part() => {
                runtime.spawn(async move {
                    let result = run.stop().await;
                    let (service, conversation) =
                        (ending.service.clone(), ending.conversation.clone());
                    ending.write(result);
                    // The reply was saved when it ended, before this card.
                    service.persist(&conversation);
                });
            }
            _ => ending.write(None),
        }
    }
}

/// Writes the sending account into a new email that names none, so the card and
/// the send use the account the permission was decided for. A reply or forward
/// leaves from the account of its original.
fn pin_account(args: &mut serde_json::Value, account: &str) {
    let Some(object) = args.as_object_mut() else {
        return;
    };
    if ["account", "reply_to", "forward_of"]
        .iter()
        .all(|key| object.get(*key).is_none_or(serde_json::Value::is_null))
    {
        object.insert("account".to_owned(), account.into());
    }
}

/// The row of a finished card that names its undo record.
const UNDO_ROW: &str = "undo_id";

/// The row of a card that asks because of the amount limit.
const TOTAL_ROW: &str = "Total in the last hour";

/// Records `action` and returns its id. Focusing a tab goes back to the tab the
/// person had in front; without one there is nothing to go back to.
fn record(reply: &Reply, request: &ToolRequest, action: UndoAction) -> Option<String> {
    let action = match action {
        UndoAction::FocusTab { .. } => {
            let previous_tab = reply.service.front_tab(&reply.conversation)?;
            if request.args.get("tab").and_then(|tab| tab.as_str()) == Some(previous_tab.as_str()) {
                return None;
            }
            UndoAction::FocusTab { previous_tab }
        }
        other => other,
    };
    reply.service.record_undo(&reply.conversation, action)
}

/// The inner call of `call`. A call by an inner tool's own name stays as it is,
/// also when a group has the same name, for chats from before the groups.
fn resolve(tools: &dyn AppTools, specs: &[ToolSpec], call: &WorkModelToolCall) -> Resolved {
    let known = |name: &str| specs.iter().any(|spec| spec.def.name == name);
    let rows: Vec<Row> = tools
        .rows()
        .iter()
        .filter(|row| known(row.inner))
        .copied()
        .collect();
    let grouped = rows.iter().any(|row| row.group == call.name);
    let direct = known(&call.name) && call.arguments.get("action").is_none_or(Value::is_null);
    if !grouped || direct {
        return Resolved::Call {
            name: call.name.clone(),
            args: call.arguments.clone(),
        };
    }
    app_groups::resolve(&rows, &call.name, call.arguments.clone())
}

/// The name of the app tool `call` runs, as its spec has it, for the log.
pub(super) fn listed(tools: &dyn AppTools, call: &WorkModelToolCall) -> Option<String> {
    let specs = tools.specs();
    let Resolved::Call { name, .. } = resolve(tools, &specs, call) else {
        return None;
    };
    specs
        .into_iter()
        .find(|spec| spec.def.name == name)
        .map(|spec| spec.def.name)
}

/// What the model is told when a group call names no action it has.
fn wrong_action(reply: &Reply, group: &str, allowed: &[&str]) -> ToolOutcome {
    // Only a group of the closed list gets here, so its name may be logged.
    let group = app_groups::GROUPS
        .iter()
        .find(|known| known.name == group)
        .map_or("group", |known| known.name);
    reply.note(format_args!(
        "app_tool name={group} verdict=refused ok=false reason=action"
    ));
    Err(format!(
        "The argument `action` is missing or not valid. Call {group} again with one of: {}.",
        allowed.join(", ")
    ))
}

/// What a card shows before its call runs.
struct Previewed {
    preview: ToolPreview,
    /// How many things the call would change.
    items: usize,
    /// The amount limit makes the card ask and show the total.
    over_limit: bool,
}

async fn previewed(
    reply: &Reply,
    tools: &dyn AppTools,
    request: &ToolRequest,
) -> Result<Previewed, ToolRefusal> {
    let mut preview = tools.preview(request).await?;
    // A call that changes nothing is never counted and never asks for it.
    let items = usize::try_from(preview.items).unwrap_or(usize::MAX);
    let mut over_limit = false;
    if items > 0 {
        let amounts = reply.service.amounts();
        if let Amount::Ask { total } = amounts.check(&reply.conversation, items, Instant::now()) {
            over_limit = true;
            preview.rows.truncate(app_tools::MAX_PREVIEW_ROWS - 1);
            preview.rows.push((TOTAL_ROW.to_owned(), total.to_string()));
        }
    }
    Ok(Previewed {
        preview,
        items,
        over_limit,
    })
}

/// Runs the app tool `call` names, directly or through its group, or returns
/// `None` when the name is not an app tool.
pub(super) async fn run(
    reply: &Reply,
    text: &mut Text,
    call: &WorkModelToolCall,
) -> Option<ToolOutcome> {
    let tools = reply.service.app_tools();
    let specs = tools.specs();
    let (name, args) = match resolve(tools.as_ref(), &specs, call) {
        Resolved::Call { name, args } => (name, args),
        Resolved::NoAction(allowed) | Resolved::UnknownAction(allowed) => {
            return Some(wrong_action(reply, &call.name, &allowed))
        }
    };
    let spec = specs.into_iter().find(|spec| spec.def.name == name)?;
    // A chat that holds Mail the person attached runs without tools, so a call
    // a model makes anyway is refused before anything is previewed.
    if reply.service.held_mail(&reply.conversation) {
        return Some(refuse(reply, text, &spec, ToolRefusal::Unavailable));
    }
    // The request is built once: the very value previewed is the one run.
    let mut request = ToolRequest {
        profile: reply.profile,
        space: reply.space.clone(),
        conversation: reply.conversation.clone(),
        name: spec.def.name.clone(),
        args,
        done: Default::default(),
        changed: Default::default(),
    };
    let is_mail_send = spec.def.name == "mail_send";
    let account = match is_mail_send {
        true => tools.sending_account(&request).await,
        false => None,
    };
    if let Some(account) = &account {
        pin_account(&mut request.args, account);
    }
    let Previewed {
        mut preview,
        mut items,
        mut over_limit,
    } = match previewed(reply, tools.as_ref(), &request).await {
        Ok(previewed) => previewed,
        Err(refusal) => return Some(refuse(reply, text, &spec, refusal)),
    };
    let amounts = reply.service.amounts();
    let Some(mut asking) = card(&spec, Some(&preview), PageAssistToolStateV1::Asking) else {
        return Some(refuse(reply, text, &spec, ToolRefusal::Invalid));
    };
    let auto_send_email = account
        .as_deref()
        .is_some_and(|account| reply.service.may_auto_send(account));
    let inputs = permission::Inputs {
        over_limit,
        auto_send_email,
        ..reply
            .service
            .permission_inputs(&reply.conversation, spec.source, spec.risk, is_mail_send)
    };
    let mut verdict = permission::decide_call(&inputs, &request.args);
    if is_mail_send && verdict == Verdict::Run && !reply.service.reserve_auto_send(Instant::now()) {
        verdict = Verdict::Ask(Ask::Action);
    }
    let (block, verdict_name) = match verdict {
        Verdict::Run => {
            let mut running = asking;
            running.state = PageAssistToolStateV1::Running;
            let Some(block) = reply.add_block(text, PageAssistBlockV1::Tool { tool: running })
            else {
                return Some(not_shown(reply, &spec));
            };
            (block, "run")
        }
        Verdict::Ask(kind) => {
            let mut approvals = ApprovalStore::default();
            let shown = PageAssistBlockV1::Tool {
                tool: asking.clone(),
            };
            let Some(block) = reply.add_block(text, shown) else {
                return Some(not_shown(reply, &spec));
            };
            // One round for each card shown: a late yes asks again.
            loop {
                let (opened, from) = (Instant::now(), reply.service.ports().clock.now_ms());
                let approval_id = matches!(spec.risk, Risk::Destructive | Risk::Outward)
                    .then(|| approvals.issue(&request.name, &request.args, opened));
                let allowed = matches!(
                    decision(reply, block).await,
                    Ok(PageAssistDecisionV1::Approve)
                ) && reply.cancel.reason().is_none();
                if !allowed {
                    approvals.revoke_all();
                    let mut declined = asking;
                    declined.state = PageAssistToolStateV1::Declined;
                    reply.set_block(block, PageAssistBlockV1::Tool { tool: declined });
                    log(reply, &spec, "declined", false, None);
                    return Some(Err(NOT_ALLOWED.to_owned()));
                }
                let Some(id) = approval_id.as_deref() else {
                    break;
                };
                // The service's clock measures how long the card waited.
                let waited = reply.service.ports().clock.now_ms().saturating_sub(from);
                let now = opened + Duration::from_millis(waited);
                match approvals.consume(id, &request.name, &request.args, now) {
                    Ok(()) => break,
                    Err(ApprovalError::Expired) => {}
                    Err(_) => {
                        let mut refused = asking;
                        refused.state = PageAssistToolStateV1::Refused;
                        reply.set_block(block, PageAssistBlockV1::Tool { tool: refused });
                        log(reply, &spec, "approval_refused", false, None);
                        return Some(Err(NOT_ALLOWED.to_owned()));
                    }
                }
                log(reply, &spec, "expired_asked_again", false, None);
                // What the person is asked about may have changed meanwhile.
                let again = previewed(reply, tools.as_ref(), &request)
                    .await
                    .and_then(|again| {
                        card(&spec, Some(&again.preview), PageAssistToolStateV1::Asking)
                            .map(|shown| (again, shown))
                            .ok_or(ToolRefusal::Invalid)
                    });
                let (again, shown) = match again {
                    Ok(again) => again,
                    Err(refusal) => {
                        if let Some(failed) = failed_card(&spec, refusal) {
                            reply.set_block(block, failed);
                        }
                        log(reply, &spec, "refused", false, Some(refusal));
                        return Some(Err(refusal.message().into_owned()));
                    }
                };
                (preview, items, over_limit) = (again.preview, again.items, again.over_limit);
                asking = shown;
                let value = PageAssistBlockV1::Tool {
                    tool: asking.clone(),
                };
                reply.set_block(block, value);
            }
            if over_limit {
                // The person saw the total: the hour starts again.
                amounts.allowed(&reply.conversation, Instant::now());
            }
            match kind {
                Ask::MailNotice => {
                    if let Some(app) = reply.service.chat_app(&reply.conversation) {
                        reply.service.accept_mail_notice(&app);
                    }
                    // Yes to the notice is yes to reading Mail in this chat.
                    if matches!(spec.risk, Risk::Read | Risk::ReadPrivate) {
                        reply.service.allow_source(&reply.conversation, spec.source);
                    }
                }
                Ask::Source => reply.service.allow_source(&reply.conversation, spec.source),
                Ask::Action => {}
            }
            let mut running = asking;
            running.state = PageAssistToolStateV1::Running;
            reply.set_block(block, PageAssistBlockV1::Tool { tool: running });
            (block, "ask")
        }
    };
    let finish = |state| {
        card(&spec, Some(&preview), state)
            .or_else(|| card(&spec, None, state))
            .map(|tool| PageAssistBlockV1::Tool { tool })
    };
    let app = reply
        .service
        .chat_app(&reply.conversation)
        .unwrap_or_default();
    // A cancelled reply drops this future: `Stoppable` then writes the card.
    let (runner, asked) = (tools.clone(), request.clone());
    let result = Stoppable {
        run: Some((
            PartedRun::kept(async move { runner.run(&asked).await }),
            Ending {
                service: reply.service.clone(),
                conversation: reply.conversation.clone(),
                reply: reply.reply,
                app: app.clone(),
                block,
                spec: spec.clone(),
                preview: preview.clone(),
                request: request.clone(),
                over_limit,
            },
        )),
    }
    .finish()
    .await;
    match result {
        Ok(output) => {
            // What the person allowed over the limit is not counted again.
            if items > 0 && !over_limit {
                amounts.done(&reply.conversation, items, Instant::now());
            }
            let content = app_tools::cut(&output.content, app_tools::MAX_RESULT_BYTES);
            let undo_id = output
                .undo
                .or_else(|| super::undo::mail_undo(&request.changed))
                .and_then(|action| record(reply, &request, action));
            let text = content.clone();
            if let Some(kept) = entry(&reply.service, reply.reply, &app, &spec, &request, text) {
                reply
                    .service
                    .remember(&reply.conversation, kept, false, undo_id.as_deref());
            }
            if let Some(mut done) = finish(PageAssistToolStateV1::Done) {
                if let (PageAssistBlockV1::Tool { tool }, Some(id)) = (&mut done, undo_id) {
                    tool.rows.truncate(app_tools::MAX_PREVIEW_ROWS - 1);
                    tool.rows.push(PageAssistPreviewRowV1 {
                        label: UNDO_ROW.to_owned(),
                        value: id,
                    });
                }
                reply.set_block(block, done);
            }
            if spec.source == Source::Mail {
                reply.service.note_mail_read(&reply.conversation);
            }
            log(reply, &spec, verdict_name, true, None);
            Some(Ok(prompt::tool_block(&spec.def.name, &content)))
        }
        Err(refusal) => {
            if let Some(failed) = failed_card(&spec, refusal) {
                reply.set_block(block, failed);
            }
            // A look that failed found nothing to keep; a change may have
            // done a part of its work.
            if !matches!(spec.risk, Risk::Read | Risk::ReadPrivate) {
                let text = with_done(&refusal.message(), request.done.load(Ordering::Relaxed));
                if let Some(kept) = entry(&reply.service, reply.reply, &app, &spec, &request, text)
                {
                    reply
                        .service
                        .remember(&reply.conversation, kept, false, None);
                }
            }
            log(reply, &spec, verdict_name, false, Some(refusal));
            Some(Err(refusal.message().into_owned()))
        }
    }
}

/// A call whose card found no place in the reply: nobody is asked and nothing
/// runs.
fn not_shown(reply: &Reply, spec: &ToolSpec) -> ToolOutcome {
    log(reply, spec, "not_shown", false, None);
    Err(NOT_SHOWN.to_owned())
}

/// A call the adapter refused before anything ran: a label-only Failed card
/// with its reason, and a closed sentence for the model.
fn refuse(reply: &Reply, text: &mut Text, spec: &ToolSpec, refusal: ToolRefusal) -> ToolOutcome {
    if let Some(block) = failed_card(spec, refusal) {
        reply.add_block(text, block);
    }
    log(reply, spec, "refused", false, Some(refusal));
    Err(refusal.message().into_owned())
}
