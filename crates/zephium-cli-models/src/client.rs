//! [`CliModelClient`]: one model call is one print-mode run of the app.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::{json, Value};
use zephium_core::work::model::{
    WorkModelClient, WorkModelError, WorkModelEvent, WorkModelFuture, WorkModelOutcome,
    WorkModelPart, WorkModelReasoning, WorkModelRequest, WorkModelStop, WorkModelUsage,
    WorkModelWire,
};

use super::diagnostics;
use super::native;
use super::prompt;
use super::spawn::{self, OnLine, SpawnError};
use super::stream;
use super::CliApp;

/// Below the lead's own 240 s call limit, so the run ends here first.
const CALL_TIMEOUT: Duration = Duration::from_secs(230);
/// The least time between two sign-of-life events for frames without text.
const HEARTBEAT_GAP: Duration = Duration::from_millis(500);
const MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
/// The custom Antigravity agent each call runs as.
const AGY_AGENT: &str = "zephium-model";

/// Claude Code's built-in tools, denied by name as well as removed with
/// `--tools ""`, so a newer version that ignores one switch still has none.
const CLAUDE_TOOLS: &[&str] = &[
    "Bash",
    "PowerShell",
    "Edit",
    "MultiEdit",
    "Write",
    "Read",
    "Glob",
    "Grep",
    "LS",
    "WebFetch",
    "WebSearch",
    "Task",
    "Agent",
    "NotebookEdit",
    "NotebookRead",
    "TodoWrite",
    "KillShell",
    "BashOutput",
    "SlashCommand",
    "Skill",
];

/// The Antigravity agent each call runs as: no default prompt sections or
/// built-in tools, none of the person's skills, rules, plugins, subagents or
/// MCP servers. Checked with agy 1.5.8: such an agent can still list MCP
/// resources and its background tasks, and nothing else. Its one tool is
/// `finish`: agy delivers a `--json-schema` answer only through `finish`, so
/// without it every call loops until it gives up and has no structured output.
const AGY_AGENT_FILE: &str = "---\n\
name: zephium-model\n\
description: Zephium's plain language model; its only tool is finish.\n\
excludeDefaultComponents: true\n\
inheritCustomizations: false\n\
inheritMcp: false\n\
tools: [finish]\n\
---\n\
# Zephium model\n\
\n\
You are a language model answering for Zephium. Your only tool is finish, \
which delivers your answer: never run commands, read or write files, browse, \
or call MCP servers. Give the answer the request asks for through finish.\n";

/// Session-only Antigravity settings that deny every tool family even if the
/// person's own settings allow them, and keep file access in the workspace.
const AGY_SETTINGS: &str = r#"{"permissions":{"allow":[],"deny":["command(*)","read_file(*)","read_file(/)","write_file(*)","mcp(*)","read_url(*)"]},"allowNonWorkspaceAccess":false}"#;

/// Session-resume options for a non-mail CLI conversation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliResume {
    pub session_id: String,
    /// `true` resumes an existing external CLI session (`--resume`); `false`
    /// starts a new named session (`--session-id`).
    pub resume: bool,
}

/// A model call through an AI app on this computer.
pub struct CliModelClient {
    app: CliApp,
    program: PathBuf,
    timeout: Duration,
}

impl CliModelClient {
    /// A client for `app` installed at `program` (absolute, a native executable).
    pub fn new(app: CliApp, program: PathBuf) -> Result<Self, WorkModelError> {
        if !app.has_client() || !super::runnable(&program) {
            return Err(WorkModelError::BadRequest);
        }
        Ok(Self {
            app,
            program,
            timeout: CALL_TIMEOUT,
        })
    }

    /// The per-call limit, shorter in tests.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    async fn run(
        &self,
        request: WorkModelRequest,
        events: &(dyn Fn(WorkModelEvent) + Send + Sync),
    ) -> Result<WorkModelOutcome, WorkModelError> {
        self.run_with_resume(request, None, events).await
    }

    /// Runs a model call with optional CLI session resume flags (`--resume` /
    /// `--session-id` for Claude Code, `--conversation` for Antigravity).
    pub async fn run_with_resume(
        &self,
        request: WorkModelRequest,
        resume: Option<&CliResume>,
        events: &(dyn Fn(WorkModelEvent) + Send + Sync),
    ) -> Result<WorkModelOutcome, WorkModelError> {
        let started = std::time::Instant::now();
        let mut facts = CallFacts::default();
        let result = self.execute(request, resume, events, &mut facts).await;
        // One closed line per call (T-935): how it ended and how big, never
        // any text of the prompt or the answer.
        let ended = match &result {
            Ok(outcome) => format!(
                "ok stop={:?} calls={} text_bytes={}",
                outcome.stop,
                outcome
                    .assistant
                    .iter()
                    .filter(|part| matches!(part, WorkModelPart::ToolCall(_)))
                    .count(),
                outcome
                    .assistant
                    .iter()
                    .map(|part| match part {
                        WorkModelPart::Text(text) => text.len(),
                        _ => 0,
                    })
                    .sum::<usize>()
            ),
            Err(error) => format!("failed error={error:?}"),
        };
        diagnostics::note(format_args!(
            "cli call app={} resume={} {ended} native_attempts={} recovered={} cut_short={} model_messages={} rejected_answers={} output_bytes={} elapsed_ms={}",
            self.app.name(),
            resume.is_some(),
            facts.native_attempts,
            facts.recovered,
            facts.cut_short,
            facts.model_messages,
            facts.rejected_answers,
            facts.output_bytes,
            started.elapsed().as_millis()
        ));
        result
    }

    async fn execute(
        &self,
        request: WorkModelRequest,
        resume: Option<&CliResume>,
        events: &(dyn Fn(WorkModelEvent) + Send + Sync),
        facts: &mut CallFacts,
    ) -> Result<WorkModelOutcome, WorkModelError> {
        if request.model.provider != self.app.provider()
            || request.model.wire != WorkModelWire::Cli
            || !valid_model(&request.model.model)
        {
            return Err(WorkModelError::BadRequest);
        }
        let schema = prompt::schema(&request)?.to_string();
        let folder = tempfile::Builder::new()
            .prefix("zephium-cli-")
            .tempdir()
            .map_err(|_| WorkModelError::Network)?;
        let (args, stdin, extra_env): (Vec<OsString>, Vec<u8>, &[(&str, &str)]) = match self.app {
            CliApp::ClaudeCode => {
                let system = folder.path().join("system.md");
                std::fs::write(&system, prompt::claude_system(&request)?)
                    .map_err(|_| WorkModelError::Network)?;
                (
                    claude_args_with_session(&request, &system, &schema, resume),
                    prompt::render(&request, false)?.into_bytes(),
                    &[
                        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
                        ("DISABLE_AUTOUPDATER", "1"),
                    ],
                )
            }
            CliApp::Antigravity => {
                let agents = folder.path().join(".agents").join("agents");
                std::fs::create_dir_all(&agents).map_err(|_| WorkModelError::Network)?;
                std::fs::write(agents.join(format!("{AGY_AGENT}.md")), AGY_AGENT_FILE)
                    .map_err(|_| WorkModelError::Network)?;
                let line = json!({
                    "event": "user",
                    "message": { "content": prompt::render(&request, true)? },
                });
                let mut stdin = line.to_string().into_bytes();
                stdin.push(b'\n');
                (
                    agy_args_with_session(&request, &schema, self.timeout, resume),
                    stdin,
                    &[],
                )
            }
            CliApp::OpenCode => return Err(WorkModelError::BadRequest),
        };
        // Claude Code's partial lines are relayed as they arrive (cosmetic: the
        // final `result` decides what is stored). A parse problem streams
        // nothing and the answer comes out whole at the end.
        let streamed = Mutex::new(stream::Live::new());
        // Claude Code only: a model that calls an offered tool as its own is
        // told "No such tool"; its call is taken as intended and the app is
        // ended (T-935).
        let native = Mutex::new(native::Native::new(
            &prompt::offered(&request)?,
            prompt::max_calls(&request),
        ));
        // T-937: any parsed event of the app is a sign of life, even when it
        // carries no answer text (thinking, partial structured output). It is
        // relayed as an empty text event, at most once per `HEARTBEAT_GAP`, so
        // a caller's idle timer sees it and no text is added to the answer.
        let last_heartbeat = Mutex::new(None::<std::time::Instant>);
        let relay = |line: &str| {
            native
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .feed_line(line);
            let chunk = streamed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .feed_line(line);
            if let Some(chunk) = chunk {
                *last_heartbeat
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(std::time::Instant::now());
                events(WorkModelEvent::Text(chunk));
            } else if stream::is_event(line) {
                let mut last = last_heartbeat
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if last.is_none_or(|at| at.elapsed() >= HEARTBEAT_GAP) {
                    *last = Some(std::time::Instant::now());
                    drop(last);
                    events(WorkModelEvent::Text(String::new()));
                }
            }
        };
        let cut_short = || {
            native
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .should_stop()
        };
        let on_line: Option<&OnLine<'_>> = match self.app {
            CliApp::ClaudeCode => Some(&relay),
            // Antigravity's partial events are not recorded yet, so its answer
            // is emitted once, at the end.
            _ => None,
        };
        let output = spawn::run(spawn::Run {
            program: &self.program,
            args,
            cwd: folder.path(),
            stdin: Some(stdin),
            timeout: self.timeout,
            max_stdout: MAX_OUTPUT_BYTES,
            extra_env,
            on_line,
            stop_after: match self.app {
                CliApp::ClaudeCode => Some(&cut_short),
                _ => None,
            },
        })
        .await
        .map_err(|error| match error {
            SpawnError::Spawn | SpawnError::Timeout | SpawnError::Io => WorkModelError::Network,
            SpawnError::TooLarge => WorkModelError::Protocol,
        })?;
        facts.output_bytes = output.stdout.len();
        if self.app == CliApp::ClaudeCode {
            (facts.model_messages, facts.rejected_answers) = model_turns(&output.stdout);
        }
        let (structured, usage) = match self.app {
            CliApp::ClaudeCode => {
                let native = native.lock().unwrap_or_else(PoisonError::into_inner);
                facts.native_attempts = native.attempts();
                facts.cut_short = native.should_stop();
                let finished = claude_result(&output.stdout, &output.stderr);
                let has_calls = |answer: &Value| {
                    answer
                        .get("calls")
                        .and_then(Value::as_array)
                        .is_some_and(|calls| !calls.is_empty())
                };
                match (native.answer(), finished) {
                    // The app was ended after the model's own call: the call
                    // is the answer.
                    (Some(called), _) if facts.cut_short => {
                        facts.recovered = true;
                        (called, usage_of(native.usage()))
                    }
                    // It finished, but its answer holds no call while the
                    // model did try to make one.
                    (Some(called), Ok((answer, usage))) if !has_calls(&answer) => {
                        facts.recovered = true;
                        (called, usage)
                    }
                    (_, finished) => finished?,
                }
            }
            _ => agy_result(&output.stdout, &output.stderr)?,
        };
        let answer = prompt::parse(&structured, &request)?;
        drop(folder);
        // Only the part not yet relayed goes out: nothing when the streamed
        // text was the whole answer, the whole text when nothing streamed.
        let tail = match self.app {
            CliApp::ClaudeCode => streamed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .finish(&answer.text),
            _ => answer.text.clone(),
        };
        if !tail.is_empty() {
            events(WorkModelEvent::Text(tail));
        }
        let mut assistant = Vec::new();
        if !answer.text.is_empty() {
            assistant.push(WorkModelPart::Text(answer.text));
        }
        for call in &answer.calls {
            events(WorkModelEvent::ToolCall(call.clone()));
        }
        let stop = if answer.calls.is_empty() {
            WorkModelStop::EndTurn
        } else {
            WorkModelStop::ToolUse
        };
        assistant.extend(answer.calls.into_iter().map(WorkModelPart::ToolCall));
        Ok(WorkModelOutcome {
            stop,
            usage,
            assistant,
        })
    }

    /// Attempts a resumed CLI call and, if resume fails (missing/expired session
    /// or protocol error), clears the stale id (`cleared_stale_id = true`) and
    /// retries once with `replay_request`.
    pub async fn run_with_resume_or_replay(
        &self,
        request: WorkModelRequest,
        resume: Option<&CliResume>,
        replay_request: WorkModelRequest,
        events: &(dyn Fn(WorkModelEvent) + Send + Sync),
    ) -> (Result<WorkModelOutcome, WorkModelError>, bool) {
        run_with_resume_or_replay_with(
            request,
            resume.cloned(),
            replay_request,
            |req, res| async move { self.run_with_resume(req, res.as_ref(), events).await },
        )
        .await
    }
}

async fn run_with_resume_or_replay_with<F, Fut>(
    request: WorkModelRequest,
    resume: Option<CliResume>,
    replay_request: WorkModelRequest,
    mut runner: F,
) -> (Result<WorkModelOutcome, WorkModelError>, bool)
where
    F: FnMut(WorkModelRequest, Option<CliResume>) -> Fut,
    Fut: std::future::Future<Output = Result<WorkModelOutcome, WorkModelError>>,
{
    let Some(res) = resume else {
        return (runner(replay_request, None).await, false);
    };
    match runner(request, Some(res)).await {
        Ok(outcome) => (Ok(outcome), false),
        Err(WorkModelError::Protocol | WorkModelError::Network | WorkModelError::BadRequest) => {
            (runner(replay_request, None).await, true)
        }
        Err(other) => (Err(other), false),
    }
}

impl WorkModelClient for CliModelClient {
    fn call<'a>(
        &'a self,
        request: WorkModelRequest,
        events: &'a (dyn Fn(WorkModelEvent) + Send + Sync),
    ) -> WorkModelFuture<'a> {
        Box::pin(self.run(request, events))
    }
}

fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 96
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'[' | b']'))
}

fn effort(reasoning: WorkModelReasoning) -> &'static str {
    match reasoning {
        WorkModelReasoning::Low => "low",
        WorkModelReasoning::Medium => "medium",
        WorkModelReasoning::High => "high",
        WorkModelReasoning::XHigh => "xhigh",
        WorkModelReasoning::Max => "max",
    }
}

/// `claude -p` as a plain model: no tools, MCP servers, skills, settings files
/// or saved session; the system text from a private file, the prompt on stdin.
#[cfg(test)]
pub(crate) fn claude_args(
    request: &WorkModelRequest,
    system: &Path,
    schema: &str,
) -> Vec<OsString> {
    claude_args_with_session(request, system, schema, None)
}

pub(crate) fn claude_args_with_session(
    request: &WorkModelRequest,
    system: &Path,
    schema: &str,
    resume: Option<&CliResume>,
) -> Vec<OsString> {
    // stream-json needs --verbose in print mode; the partial lines carry the
    // answer text as it is written, and the `result` line stays the authority.
    let mut args: Vec<OsString> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    match resume {
        Some(res) => {
            args.push(
                if res.resume {
                    "--resume"
                } else {
                    "--session-id"
                }
                .into(),
            );
            args.push(res.session_id.as_str().into());
        }
        None => args.push("--no-session-persistence".into()),
    }
    args.extend(
        [
            "--model",
            &request.model.model,
            "--setting-sources",
            "",
            "--strict-mcp-config",
            "--tools",
            "",
            "--disable-slash-commands",
            "--permission-prompts",
            "none",
            "--json-schema",
            schema,
        ]
        .into_iter()
        .map(OsString::from),
    );
    args.push("--system-prompt-file".into());
    args.push(system.as_os_str().to_owned());
    // Every alias takes `--effort`: `haiku` runs Haiku 5.5 since Claude Code
    // 2.1.341 (T-775).
    if let Some(reasoning) = request.reasoning {
        args.push("--effort".into());
        args.push(effort(reasoning).into());
    }
    args.push("--disallowedTools".into());
    args.extend(CLAUDE_TOOLS.iter().map(OsString::from));
    args
}

/// `agy` reading one stream-json turn from stdin, as the tool-less agent.
#[cfg(test)]
pub(crate) fn agy_args(
    request: &WorkModelRequest,
    schema: &str,
    timeout: Duration,
) -> Vec<OsString> {
    agy_args_with_session(request, schema, timeout, None)
}

pub(crate) fn agy_args_with_session(
    request: &WorkModelRequest,
    schema: &str,
    timeout: Duration,
    resume: Option<&CliResume>,
) -> Vec<OsString> {
    // Its own limit a little under ours, so it reports a partial answer itself.
    let limit = format!("{}s", timeout.as_secs().saturating_sub(5).max(1));
    let mut args: Vec<OsString> = [
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--json-schema",
        schema,
        "--agent",
        AGY_AGENT,
        "--model",
        &request.model.model,
        "--disable-slash-commands",
        "--sandbox",
        "--print-timeout",
        &limit,
        "--settings",
        AGY_SETTINGS,
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    if let Some(res) = resume {
        args.push("--conversation".into());
        args.push(res.session_id.as_str().into());
    }
    args
}

/// A closed failure for an app's own error text; the text is not kept.
pub(crate) fn classify(text: &str) -> Option<WorkModelError> {
    let text = text.to_ascii_lowercase();
    let any = |hints: &[&str]| hints.iter().any(|hint| text.contains(hint));
    if any(&[
        "usage limit",
        "limit reached",
        "hit your limit",
        "rate limit",
        "rate_limit",
        "resource_exhausted",
        "resource exhausted",
        "quota",
        "out of credits",
        "too many requests",
    ]) {
        return Some(WorkModelError::RateLimited {
            retry_after_ms: None,
        });
    }
    if any(&[
        "not logged in",
        "/login",
        "please log in",
        "log in again",
        "sign in",
        "not signed in",
        "unauthenticated",
        "authentication",
        "oauth token",
        "invalid api key",
        "credentials",
    ]) {
        return Some(WorkModelError::MissingKey);
    }
    if any(&[
        "prompt is too long",
        "context length",
        "context window",
        "too many tokens",
    ]) {
        return Some(WorkModelError::ContextTooLong);
    }
    if any(&["overloaded", "unavailable", "529", "503"]) {
        return Some(WorkModelError::Overloaded);
    }
    if any(&[
        "not recognized as a known model",
        "invalid model",
        "unknown agent",
    ]) {
        return Some(WorkModelError::BadRequest);
    }
    None
}

fn number(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn json_object(bytes: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(bytes).ok()?.trim();
    serde_json::from_str::<Value>(text)
        .ok()
        .or_else(|| {
            text.lines()
                .rev()
                .find_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        })
        .filter(Value::is_object)
}

fn failure(text: &str, stderr: &[u8]) -> WorkModelError {
    classify(text)
        .or_else(|| classify(&String::from_utf8_lossy(stderr)))
        .unwrap_or(WorkModelError::Protocol)
}

/// Claude Code's final `result` object. With stream-json the output is many
/// lines and the answer is the last line whose `type` is `result`; partial and
/// unreadable lines are skipped. With a single JSON object (the older
/// `--output-format json`) the whole output, or its last line, is used.
fn claude_final(stdout: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(stdout).ok()?;
    text.lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .find(|value| {
            value.is_object() && value.get("type").and_then(Value::as_str) == Some("result")
        })
        .or_else(|| json_object(stdout))
}

/// Claude Code's `usage` object as a model usage.
fn usage_of(usage: &Value) -> WorkModelUsage {
    let fresh = number(usage, "input_tokens");
    let written = number(usage, "cache_creation_input_tokens");
    let read = number(usage, "cache_read_input_tokens");
    WorkModelUsage {
        input_tokens: fresh.saturating_add(written).saturating_add(read),
        cached_input_tokens: read,
        cache_write_input_tokens: written,
        output_tokens: number(usage, "output_tokens"),
        reasoning_tokens: 0,
        // Runs on the person's subscription: no charge to account for.
        cost_micros: Some(0),
    }
}

/// What one call came to, for its diagnostics line.
#[derive(Default)]
struct CallFacts {
    /// Native calls to offered tools the model made (T-935).
    native_attempts: usize,
    /// The answer's calls came from them.
    recovered: bool,
    /// The app was ended after such a call.
    cut_short: bool,
    /// Messages the model started in this run (T-1619): more than one means
    /// the model was called again.
    model_messages: usize,
    /// Structured answers the app refused, so the model had to answer again.
    rejected_answers: usize,
    output_bytes: usize,
}

/// Counts, from Claude Code's output lines, the messages the model started and
/// the structured answers the app refused. Numbers only, for diagnostics.
fn model_turns(stdout: &[u8]) -> (usize, usize) {
    let mut messages = 0;
    let mut rejected = 0;
    let mut answers = Vec::new();
    for line in String::from_utf8_lossy(stdout).lines() {
        // Most lines are partial text; only these three kinds are read.
        if !["message_start", "StructuredOutput", "tool_result"]
            .iter()
            .any(|hint| line.contains(hint))
        {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let blocks = value["message"]["content"].as_array();
        match value["type"].as_str() {
            Some("stream_event") if value["event"]["type"] == "message_start" => messages += 1,
            Some("assistant") => answers.extend(
                blocks
                    .into_iter()
                    .flatten()
                    .filter(|block| block["name"] == "StructuredOutput")
                    .filter_map(|block| block["id"].as_str().map(str::to_owned)),
            ),
            Some("user") => {
                rejected += blocks
                    .into_iter()
                    .flatten()
                    .filter(|block| block["is_error"] == true)
                    .filter_map(|block| block["tool_use_id"].as_str())
                    .filter(|id| answers.iter().any(|answer| answer == id))
                    .count();
            }
            _ => {}
        }
    }
    (messages, rejected)
}

/// Claude Code's `result` event (`--output-format stream-json`, or `json`).
pub(crate) fn claude_result(
    stdout: &[u8],
    stderr: &[u8],
) -> Result<(Value, WorkModelUsage), WorkModelError> {
    let Some(result) = claude_final(stdout) else {
        return Err(failure("", stderr));
    };
    let text = result.get("result").and_then(Value::as_str).unwrap_or("");
    if result.get("is_error") == Some(&Value::Bool(true))
        || result.get("subtype").and_then(Value::as_str) != Some("success")
    {
        let subtype = result.get("subtype").and_then(Value::as_str).unwrap_or("");
        return Err(failure(&format!("{subtype} {text}"), stderr));
    }
    let usage = usage_of(result.get("usage").unwrap_or(&Value::Null));
    let structured = match result.get("structured_output") {
        Some(value) if value.is_object() => value.clone(),
        // An older app may put the JSON answer in its text instead, possibly
        // fenced or followed by its text again (T-766).
        _ => serde_json::from_str::<Value>(text)
            .ok()
            .filter(Value::is_object)
            .or_else(|| prompt::envelope_in_text(text).map(Value::Object))
            .ok_or(WorkModelError::Protocol)?,
    };
    Ok((structured, usage))
}

/// Antigravity's stream-json `result` event.
pub(crate) fn agy_result(
    stdout: &[u8],
    stderr: &[u8],
) -> Result<(Value, WorkModelUsage), WorkModelError> {
    let text = std::str::from_utf8(stdout).map_err(|_| WorkModelError::Protocol)?;
    let result = text
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .find(|event| event.get("event").and_then(Value::as_str) == Some("result"))
        .and_then(|event| event.get("result").cloned())
        .or_else(|| json_object(stdout).filter(|value| value.get("status").is_some()));
    let Some(result) = result else {
        return Err(failure("", stderr));
    };
    if result.get("status").and_then(Value::as_str) != Some("SUCCESS") {
        let error = result.get("error").and_then(Value::as_str).unwrap_or("");
        return Err(
            match result.get("finished_reason").and_then(Value::as_str) {
                Some("print_timeout") => WorkModelError::Network,
                _ => failure(error, stderr),
            },
        );
    }
    let usage = result.get("usage").cloned().unwrap_or(Value::Null);
    let input = number(&usage, "input_tokens");
    let usage = WorkModelUsage {
        input_tokens: input,
        cached_input_tokens: number(&usage, "cache_read_tokens").min(input),
        cache_write_input_tokens: 0,
        output_tokens: number(&usage, "output_tokens"),
        reasoning_tokens: number(&usage, "thinking_tokens"),
        cost_micros: Some(0),
    };
    let structured = result
        .get("structured_output")
        .filter(|value| value.is_object())
        .cloned()
        .ok_or(WorkModelError::Protocol)?;
    Ok((structured, usage))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::tests::request;
    use zephium_core::work::model::WorkModelToolChoice;

    #[test]
    fn claude_runs_without_tools_settings_or_prompt_in_argv() {
        let mut request = request(&["search"], WorkModelToolChoice::Auto);
        request.reasoning = Some(WorkModelReasoning::High);
        let args: Vec<String> = claude_args(&request, Path::new("/tmp/system.md"), "{}")
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let after = |flag: &str| {
            args.iter()
                .position(|arg| arg == flag)
                .map(|index| args[index + 1].clone())
        };
        assert_eq!(args[0], "-p");
        assert_eq!(after("--output-format").as_deref(), Some("stream-json"));
        assert!(args.contains(&"--verbose".into()));
        assert!(args.contains(&"--include-partial-messages".into()));
        assert_eq!(after("--tools").as_deref(), Some(""));
        assert_eq!(after("--setting-sources").as_deref(), Some(""));
        assert_eq!(after("--model").as_deref(), Some("sonnet"));
        assert_eq!(after("--effort").as_deref(), Some("high"));
        assert!(args.contains(&"--strict-mcp-config".into()));
        assert!(args.contains(&"--no-session-persistence".into()));
        assert!(!args.contains(&"--bare".into()));
        assert!(args.contains(&"Bash".into()) && args.contains(&"WebFetch".into()));
        assert!(!args
            .iter()
            .any(|arg| arg.contains("Hello") || arg.contains("Be brief")));
        // Haiku 5.5 takes effort too (T-775), every level as written.
        let mut haiku = request.clone();
        haiku.model.model = "haiku".into();
        for (reasoning, word) in [
            (WorkModelReasoning::Low, "low"),
            (WorkModelReasoning::Medium, "medium"),
            (WorkModelReasoning::High, "high"),
            (WorkModelReasoning::XHigh, "xhigh"),
            (WorkModelReasoning::Max, "max"),
        ] {
            haiku.reasoning = Some(reasoning);
            let args: Vec<String> = claude_args(&haiku, Path::new("/s"), "{}")
                .into_iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            let at = args.iter().position(|arg| arg == "--effort").unwrap();
            assert_eq!(args[at + 1], word);
            assert_eq!(args.iter().filter(|arg| *arg == "--effort").count(), 1);
        }
        // No level chosen: no flag, so the app keeps its own default.
        haiku.reasoning = None;
        assert!(!claude_args(&haiku, Path::new("/s"), "{}").contains(&"--effort".into()));
    }

    #[test]
    fn agy_runs_as_the_toolless_agent_with_denying_settings() {
        let request = request(&["search"], WorkModelToolChoice::Auto);
        let args: Vec<String> = agy_args(&request, "{}", Duration::from_secs(230))
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let after = |flag: &str| {
            args.iter()
                .position(|arg| arg == flag)
                .map(|index| args[index + 1].clone())
        };
        assert_eq!(after("--agent").as_deref(), Some(AGY_AGENT));
        assert_eq!(after("--input-format").as_deref(), Some("stream-json"));
        assert_eq!(after("--print-timeout").as_deref(), Some("225s"));
        assert!(args.contains(&"--sandbox".into()));
        assert!(!args.iter().any(|arg| arg == "-p" || arg.contains("Hello")));
        let settings: Value = serde_json::from_str(AGY_SETTINGS).unwrap();
        assert!(settings["permissions"]["deny"]
            .as_array()
            .unwrap()
            .contains(&json!("command(*)")));
        assert!(AGY_AGENT_FILE.contains("tools: [finish]"));
    }

    #[test]
    fn model_turns_counts_messages_and_only_refused_answers() {
        let stream = concat!(
            r#"{"type":"stream_event","event":{"type":"message_start"}}"#,
            "\n",
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"n1","name":"mail_search","input":{}},{"type":"tool_use","id":"a1","name":"StructuredOutput","input":{}}]}}"#,
            "\n",
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"n1","is_error":true},{"type":"tool_result","tool_use_id":"a1","is_error":true}]}}"#,
            "\nnot json message_start\n",
            r#"{"type":"stream_event","event":{"type":"message_start"}}"#,
            "\n",
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"a2","name":"StructuredOutput","input":{}}]}}"#,
            "\n",
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a2","content":"ok"}]}}"#,
        );
        assert_eq!(model_turns(stream.as_bytes()), (2, 1));
        assert_eq!(model_turns(b""), (0, 0));
    }

    #[test]
    fn claude_result_takes_the_last_result_line_of_a_stream() {
        let usage = r#"{"input_tokens":10,"cache_creation_input_tokens":2,"cache_read_input_tokens":30,"output_tokens":4}"#;
        let result_line = format!(
            r#"{{"type":"result","subtype":"success","is_error":false,"result":"","structured_output":{{"text":"hi","calls":[]}},"usage":{usage}}}"#
        );
        let stream = format!(
            "{}\n{}\nnot json at all\n{}\n{}\n",
            r#"{"type":"system","subtype":"init"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{\"text\":\"hi"}}}"#,
            r#"{"type":"assistant","message":{"content":[]}}"#,
            result_line,
        );
        let (structured, usage) = claude_result(stream.as_bytes(), b"").unwrap();
        assert_eq!(structured["text"], "hi");
        assert_eq!((usage.input_tokens, usage.output_tokens), (42, 4));
        // The old single object, on one line and pretty-printed, still works.
        let single = br#"{"type":"result","subtype":"success","is_error":false,"result":"","structured_output":{"text":"one","calls":[]}}"#;
        assert_eq!(claude_result(single, b"").unwrap().0["text"], "one");
        let pretty = b"{\n  \"type\": \"result\",\n  \"subtype\": \"success\",\n  \"is_error\": false,\n  \"result\": \"\",\n  \"structured_output\": {\"text\": \"pretty\", \"calls\": []}\n}\n";
        assert_eq!(claude_result(pretty, b"").unwrap().0["text"], "pretty");
        // No structured output: the answer written as text, fenced or followed
        // by its text again, is still read as the answer (T-766).
        for written in [
            r#"{\"text\": \"OK\", \"calls\": []}OK"#,
            r#"```json\n{\"text\": \"OK\", \"calls\": []}\n```"#,
        ] {
            let line = format!(
                r#"{{"type":"result","subtype":"success","is_error":false,"result":"{written}"}}"#
            );
            assert_eq!(
                claude_result(line.as_bytes(), b"").unwrap().0["text"],
                "OK",
                "{written}"
            );
        }
        let prose =
            br#"{"type":"result","subtype":"success","is_error":false,"result":"Just words."}"#;
        assert_eq!(
            claude_result(prose, b"").err(),
            Some(WorkModelError::Protocol)
        );
        // A stream that ends before its result is a protocol error, as before.
        let cut = br#"{"type":"stream_event","event":{"type":"message_start"}}"#;
        assert_eq!(
            claude_result(cut, b"").err(),
            Some(WorkModelError::Protocol)
        );
    }

    #[test]
    fn claude_result_keeps_the_calls_of_a_structured_answer() {
        // The answer as Claude Code delivers it: a StructuredOutput tool call
        // in the stream, and the same object as the result's structured output.
        let stream = concat!(
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"StructuredOutput","input":{"text":"Looking.","calls":[{"name":"inspect_style","arguments":{"page":"a"}}]}}]}}"#,
            "\n",
            r#"{"type":"result","subtype":"success","is_error":false,"result":"","structured_output":{"text":"Looking.","calls":[{"name":"inspect_style","arguments":{"page":"a"}}]},"usage":{"input_tokens":2,"output_tokens":9}}"#,
            "\n",
        );
        let (structured, usage) = claude_result(stream.as_bytes(), b"").unwrap();
        assert_eq!(structured["calls"][0]["name"], "inspect_style");
        assert_eq!(structured["calls"][0]["arguments"]["page"], "a");
        assert_eq!(usage.output_tokens, 9);
        let mut request = request(&["inspect_style"], WorkModelToolChoice::Auto);
        request.parallel_tools = false;
        let answer = prompt::parse(&structured, &request).unwrap();
        assert_eq!(answer.calls.len(), 1);
        assert_eq!(answer.calls[0].name, "inspect_style");
    }

    #[test]
    fn results_and_failures_map_without_app_text() {
        let ok = br#"{"type":"result","subtype":"success","is_error":false,"result":"","structured_output":{"text":"hi","calls":[]},"usage":{"input_tokens":5,"cache_creation_input_tokens":7,"cache_read_input_tokens":100,"output_tokens":9},"total_cost_usd":0.2}"#;
        let (structured, usage) = claude_result(ok, b"").unwrap();
        assert_eq!(structured["text"], "hi");
        assert_eq!(
            (
                usage.input_tokens,
                usage.cached_input_tokens,
                usage.cache_write_input_tokens,
                usage.output_tokens,
                usage.cost_micros
            ),
            (112, 100, 7, 9, Some(0))
        );
        let limit = br#"{"type":"result","subtype":"success","is_error":true,"result":"Claude AI usage limit reached|1760000000"}"#;
        assert!(matches!(
            claude_result(limit, b"").err(),
            Some(WorkModelError::RateLimited { .. })
        ));
        let login = br#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in - Please run /login"}"#;
        assert_eq!(
            claude_result(login, b"").err(),
            Some(WorkModelError::MissingKey)
        );
        assert_eq!(
            claude_result(b"garbage", b"").err(),
            Some(WorkModelError::Protocol)
        );
        assert_eq!(
            claude_result(b"", b"Error: Invalid API key").err(),
            Some(WorkModelError::MissingKey)
        );
        let retries =
            br#"{"type":"result","subtype":"error_max_structured_output_retries","is_error":true}"#;
        assert_eq!(
            claude_result(retries, b"").err(),
            Some(WorkModelError::Protocol)
        );
        let agy = b"{\"event\":\"init\"}\n{\"event\":\"result\",\"result\":{\"status\":\"SUCCESS\",\"structured_output\":{\"text\":\"ok\"},\"usage\":{\"input_tokens\":100,\"output_tokens\":30,\"thinking_tokens\":20,\"cache_read_tokens\":60}}}\n";
        let (structured, usage) = agy_result(agy, b"").unwrap();
        assert_eq!(structured["text"], "ok");
        assert_eq!(
            (
                usage.input_tokens,
                usage.cached_input_tokens,
                usage.reasoning_tokens
            ),
            (100, 60, 20)
        );
        let quota = br#"{"event":"result","result":{"status":"ERROR","error":"RESOURCE_EXHAUSTED: quota"}}"#;
        assert!(matches!(
            agy_result(quota, b"").err(),
            Some(WorkModelError::RateLimited { .. })
        ));
        let timeout =
            br#"{"event":"result","result":{"status":"ERROR","finished_reason":"print_timeout"}}"#;
        assert_eq!(
            agy_result(timeout, b"").err(),
            Some(WorkModelError::Network)
        );
        assert_eq!(classify("something odd"), None);
    }

    fn fake_request(app: CliApp) -> WorkModelRequest {
        use zephium_core::work::model::*;
        WorkModelRequest {
            image_fence: None,
            cache_key: None,
            model: WorkModelRef {
                provider: app.provider(),
                model: "sonnet".into(),
                wire: WorkModelWire::Cli,
            },
            system: Vec::new(),
            tools: Vec::new(),
            messages: vec![WorkModelMessage::User(vec![WorkModelPart::Text(
                "hi".into(),
            )])],
            max_output_tokens: 1024,
            reasoning: None,
            native_search: false,
            parallel_tools: false,
            tool_choice: WorkModelToolChoice::Auto,
            volatile_tail: 0,
        }
    }

    #[test]
    fn resume_args_include_session_or_conversation_and_keep_plain_model_flags() {
        let req_claude = fake_request(CliApp::ClaudeCode);
        let res = CliResume {
            session_id: "sess-uuid-1".into(),
            resume: true,
        };
        let args = claude_args_with_session(&req_claude, Path::new("sys.md"), "{}", Some(&res));
        let strs: Vec<String> = args
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(strs.contains(&"--resume".to_owned()));
        assert!(strs.contains(&"sess-uuid-1".to_owned()));
        assert!(!strs.contains(&"--no-session-persistence".to_owned()));
        assert!(strs.contains(&"--strict-mcp-config".to_owned()));
        assert!(strs.contains(&"--tools".to_owned()));
        assert!(strs.contains(&"--permission-prompts".to_owned()));

        let req_agy = fake_request(CliApp::Antigravity);
        let agy = agy_args_with_session(&req_agy, "{}", Duration::from_secs(30), Some(&res));
        let agy_strs: Vec<String> = agy
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(agy_strs.contains(&"--conversation".to_owned()));
        assert!(agy_strs.contains(&"sess-uuid-1".to_owned()));
        assert!(agy_strs.contains(&"--sandbox".to_owned()));
    }

    #[tokio::test]
    async fn fake_cli_resumes_and_falls_back_to_replay_on_expired_session() {
        use zephium_core::work::model::{
            WorkModelOutcome, WorkModelPart, WorkModelStop, WorkModelUsage,
        };

        let req = fake_request(CliApp::ClaudeCode);
        let replay = fake_request(CliApp::ClaudeCode);

        let ok_outcome = || WorkModelOutcome {
            stop: WorkModelStop::EndTurn,
            usage: WorkModelUsage::default(),
            assistant: vec![WorkModelPart::Text("ok".into())],
        };

        // 1. Valid resume succeeds without clearing id
        let good = CliResume {
            session_id: "good-id".into(),
            resume: true,
        };
        let mut seen = Vec::new();
        let (res_ok, cleared) =
            run_with_resume_or_replay_with(req.clone(), Some(good), replay.clone(), |_, res| {
                seen.push(res.map(|r| r.session_id));
                let out = ok_outcome();
                async move { Ok(out) }
            })
            .await;
        assert!(res_ok.is_ok());
        assert!(!cleared);
        assert_eq!(seen, vec![Some("good-id".into())]);

        // 2. Expired resume fails with Protocol and automatically falls back to replay, clearing stale id
        let expired = CliResume {
            session_id: "expired-id".into(),
            resume: true,
        };
        let mut seen2 = Vec::new();
        let (res_fallback, cleared2) =
            run_with_resume_or_replay_with(req, Some(expired), replay, |_, res| {
                let is_resume = res.is_some();
                seen2.push(res.map(|r| r.session_id));
                let out = ok_outcome();
                async move {
                    if is_resume {
                        Err(WorkModelError::Protocol)
                    } else {
                        Ok(out)
                    }
                }
            })
            .await;
        assert!(res_fallback.is_ok());
        assert!(cleared2);
        assert_eq!(seen2, vec![Some("expired-id".into()), None]);
    }
}
