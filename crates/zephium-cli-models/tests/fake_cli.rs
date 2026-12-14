//! Runs the client and the scan against the crate's fake app, never a real one.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use zephium_cli_models::{scan_at, CliApp, CliAppState, CliModelClient};
use zephium_core::work::model::{
    WorkModelClient, WorkModelError, WorkModelEvent, WorkModelMessage, WorkModelPart, WorkModelRef,
    WorkModelRequest, WorkModelStop, WorkModelSystemBlock, WorkModelTool, WorkModelToolChoice,
    WorkModelWire,
};

const FAKE: &str = env!("CARGO_BIN_EXE_zephium-cli-models-fake");

fn request(app: CliApp, prompt: &str, choice: WorkModelToolChoice) -> WorkModelRequest {
    WorkModelRequest {
        image_fence: None,
        model: WorkModelRef {
            provider: app.provider(),
            wire: WorkModelWire::Cli,
            model: "sonnet".into(),
        },
        system: vec![WorkModelSystemBlock {
            text: "SYSTEM_MARKER be brief.".into(),
            cache: true,
        }],
        tools: vec![WorkModelTool {
            name: "open_page".into(),
            description: "Opens a page.".into(),
            schema: json!({"type": "object", "properties": {"q": {"type": "string"}}}),
            strict: false,
        }],
        messages: vec![WorkModelMessage::User(vec![WorkModelPart::Text(
            prompt.into(),
        )])],
        max_output_tokens: 1000,
        reasoning: None,
        native_search: false,
        parallel_tools: true,
        tool_choice: choice,
        volatile_tail: 0,
        cache_key: None,
    }
}

async fn call(
    app: CliApp,
    prompt: &str,
    choice: WorkModelToolChoice,
    timeout: Duration,
) -> (
    Result<zephium_core::work::model::WorkModelOutcome, WorkModelError>,
    Vec<WorkModelEvent>,
) {
    let client = CliModelClient::new(app, PathBuf::from(FAKE))
        .unwrap()
        .with_timeout(timeout);
    let seen = Mutex::new(Vec::new());
    let events = |event: WorkModelEvent| {
        if !is_heartbeat(&event) {
            seen.lock().unwrap().push(event);
        }
    };
    let result = client.call(request(app, prompt, choice), &events).await;
    (result, seen.into_inner().unwrap())
}

const LONG: Duration = Duration::from_secs(60);

/// T-937: an empty text event only tells the caller the app is alive.
fn is_heartbeat(event: &WorkModelEvent) -> bool {
    matches!(event, WorkModelEvent::Text(text) if text.is_empty())
}

#[tokio::test]
async fn tool_calls_and_text_come_back_as_parts_and_events() {
    for app in [CliApp::ClaudeCode, CliApp::Antigravity] {
        let (outcome, events) =
            call(app, "please FAKE_CALL", WorkModelToolChoice::Required, LONG).await;
        let outcome = outcome.unwrap();
        assert_eq!(outcome.stop, WorkModelStop::ToolUse, "{app:?}");
        let calls: Vec<_> = outcome
            .assistant
            .iter()
            .filter_map(|part| match part {
                WorkModelPart::ToolCall(call) => Some(call.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "open_page");
        assert_eq!(calls[0].arguments, json!({"q": "fake"}));
        assert!(!calls[0].id.is_empty());
        assert!(matches!(&events[0], WorkModelEvent::Text(text) if text == "Calling."));
        assert!(matches!(&events[1], WorkModelEvent::ToolCall(call) if call.id == calls[0].id));
        assert_eq!(outcome.usage.cost_micros, Some(0));
        assert!(outcome.usage.input_tokens > 0);

        let (outcome, events) = call(app, "just talk", WorkModelToolChoice::Auto, LONG).await;
        let outcome = outcome.unwrap();
        assert_eq!(outcome.stop, WorkModelStop::EndTurn);
        assert!(
            matches!(&events[..], [WorkModelEvent::Text(text)] if text == "Hello from the fake.")
        );
    }
}

#[tokio::test]
async fn prompt_goes_on_stdin_with_a_private_folder_and_allowlisted_environment() {
    for app in [CliApp::ClaudeCode, CliApp::Antigravity] {
        let (outcome, events) = call(app, "FAKE_ECHO", WorkModelToolChoice::Auto, LONG).await;
        outcome.unwrap();
        let [WorkModelEvent::Text(text)] = &events[..] else {
            panic!("{app:?}: one text event");
        };
        let echo: Value = serde_json::from_str(text).unwrap();
        assert_eq!(echo["prompt_in_argv"], false, "{app:?}");
        let args = echo["args"].as_array().unwrap();
        assert!(!args
            .iter()
            .any(|arg| arg.as_str().unwrap().contains("SYSTEM_MARKER")));
        let env: Vec<&str> = echo["env"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap())
            .collect();
        assert!(env.iter().any(|name| name.eq_ignore_ascii_case("PATH")));
        assert!(!env
            .iter()
            .any(|name| name.to_ascii_uppercase().ends_with("API_KEY")));
        let cwd = echo["cwd"].as_str().unwrap();
        assert!(cwd.contains("zephium-cli-"), "{cwd}");
        match app {
            CliApp::ClaudeCode => {
                assert!(echo["system"].as_str().unwrap().contains("SYSTEM_MARKER"));
                assert!(args.iter().any(|arg| arg == "--tools"));
            }
            _ => {
                assert!(echo["agent"].as_str().unwrap().contains("tools: [finish]"));
                assert!(args.iter().any(|arg| arg == "zephium-model"));
            }
        }
        // The private folder is removed after the call.
        assert!(!std::path::Path::new(cwd).exists());
    }
}

#[tokio::test]
async fn failures_are_closed_and_runs_are_bounded() {
    for app in [CliApp::ClaudeCode, CliApp::Antigravity] {
        let (result, events) = call(app, "FAKE_LIMIT", WorkModelToolChoice::Auto, LONG).await;
        assert!(
            matches!(result.err(), Some(WorkModelError::RateLimited { .. })),
            "{app:?}"
        );
        assert!(events.is_empty());
        let (result, _) = call(app, "FAKE_LOGIN", WorkModelToolChoice::Auto, LONG).await;
        assert_eq!(result.err(), Some(WorkModelError::MissingKey), "{app:?}");
        let (result, _) = call(app, "FAKE_GARBAGE", WorkModelToolChoice::Auto, LONG).await;
        assert_eq!(result.err(), Some(WorkModelError::Protocol), "{app:?}");
        let (result, _) = call(app, "FAKE_BADARGS", WorkModelToolChoice::Auto, LONG).await;
        assert_eq!(result.err(), Some(WorkModelError::Protocol), "{app:?}");
        let (result, _) = call(app, "FAKE_HUGE", WorkModelToolChoice::Auto, LONG).await;
        assert_eq!(result.err(), Some(WorkModelError::Protocol), "{app:?}");
        let started = Instant::now();
        let (result, _) = call(
            app,
            "FAKE_SLEEP",
            WorkModelToolChoice::Auto,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(result.err(), Some(WorkModelError::Network), "{app:?}");
        assert!(started.elapsed() < Duration::from_secs(20));
    }
    // A request for another provider or wire never runs the app.
    let client = CliModelClient::new(CliApp::ClaudeCode, PathBuf::from(FAKE)).unwrap();
    let mut wrong = request(CliApp::Antigravity, "x", WorkModelToolChoice::Auto);
    let ignore = |_: WorkModelEvent| {};
    assert_eq!(
        client.call(wrong.clone(), &ignore).await.err(),
        Some(WorkModelError::BadRequest)
    );
    wrong.model.provider = CliApp::ClaudeCode.provider();
    wrong.model.model = "sonnet; rm".into();
    assert_eq!(
        client.call(wrong, &ignore).await.err(),
        Some(WorkModelError::BadRequest)
    );
    assert!(CliModelClient::new(CliApp::OpenCode, PathBuf::from(FAKE)).is_err());
    assert!(CliModelClient::new(CliApp::ClaudeCode, PathBuf::from("fake.exe")).is_err());
}

#[tokio::test]
async fn dropping_a_call_ends_the_app() {
    let client = CliModelClient::new(CliApp::ClaudeCode, PathBuf::from(FAKE)).unwrap();
    let ignore = |_: WorkModelEvent| {};
    let started = Instant::now();
    let dropped = tokio::time::timeout(
        Duration::from_millis(500),
        client.call(
            request(CliApp::ClaudeCode, "FAKE_SLEEP", WorkModelToolChoice::Auto),
            &ignore,
        ),
    )
    .await;
    assert!(dropped.is_err());
    assert!(started.elapsed() < Duration::from_secs(5));
}

/// One Claude call of the fake in `mode`, with the time each event arrived and
/// the time the call returned.
async fn streamed_call(
    mode: &str,
    prompt: &str,
    choice: WorkModelToolChoice,
) -> (
    Result<zephium_core::work::model::WorkModelOutcome, WorkModelError>,
    Vec<(Instant, WorkModelEvent)>,
    Instant,
) {
    let (_keep, program) = fake_copy("claude", mode);
    let client = CliModelClient::new(CliApp::ClaudeCode, program)
        .unwrap()
        .with_timeout(LONG);
    let seen = Mutex::new(Vec::new());
    let events = |event: WorkModelEvent| {
        if !is_heartbeat(&event) {
            seen.lock().unwrap().push((Instant::now(), event));
        }
    };
    let result = client
        .call(request(CliApp::ClaudeCode, prompt, choice), &events)
        .await;
    let finished = Instant::now();
    (result, seen.into_inner().unwrap(), finished)
}

/// The text of every text event, in order.
fn streamed_text(events: &[(Instant, WorkModelEvent)]) -> String {
    events
        .iter()
        .filter_map(|(_, event)| match event {
            WorkModelEvent::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn claude_text_streams_before_the_run_ends_and_is_never_repeated() {
    let (outcome, events, finished) =
        streamed_call("stream", "just talk", WorkModelToolChoice::Auto).await;
    let outcome = outcome.unwrap();
    // The fake waits 1.2 s after its first partial line, so the first piece
    // reached the page while the app was still running.
    let (first, _) = events.first().expect("a streamed piece");
    assert!(finished.duration_since(*first) >= Duration::from_secs(1));
    assert!(events.len() >= 2, "the answer came in pieces");
    // Pieces plus the tail make the answer, exactly once.
    assert_eq!(streamed_text(&events), "Hello from the fake.");
    assert!(matches!(
        &outcome.assistant[..],
        [WorkModelPart::Text(text)] if text == "Hello from the fake."
    ));
}

#[tokio::test]
async fn streamed_runs_keep_usage_and_the_same_errors() {
    let (outcome, _, _) = streamed_call("stream", "just talk", WorkModelToolChoice::Auto).await;
    let usage = outcome.unwrap().usage;
    assert_eq!(usage.input_tokens, 42);
    assert_eq!(usage.cached_input_tokens, 30);
    assert_eq!(usage.cache_write_input_tokens, 2);
    assert_eq!(usage.output_tokens, 4);
    assert_eq!(usage.cost_micros, Some(0));
    for prompt in ["FAKE_LIMIT", "FAKE_LOGIN"] {
        // Partial text came out before the error result; the error is the same
        // as without streaming, and no tool call is ever made from the stream.
        let (streamed, events, _) =
            streamed_call("stream", prompt, WorkModelToolChoice::Auto).await;
        let (plain, _) = call(CliApp::ClaudeCode, prompt, WorkModelToolChoice::Auto, LONG).await;
        assert!(streamed.is_err(), "{prompt}");
        assert_eq!(streamed.err(), plain.err(), "{prompt}");
        assert!(!events
            .iter()
            .any(|(_, event)| matches!(event, WorkModelEvent::ToolCall(_))));
    }
}

#[tokio::test]
async fn garbage_partial_lines_do_not_break_the_streamed_result() {
    let (outcome, events, _) =
        streamed_call("stream_garbage", "just talk", WorkModelToolChoice::Auto).await;
    let outcome = outcome.unwrap();
    assert_eq!(streamed_text(&events), "Hello from the fake.");
    assert!(matches!(
        &outcome.assistant[..],
        [WorkModelPart::Text(text)] if text == "Hello from the fake."
    ));
}

#[tokio::test]
async fn a_streamed_draft_that_differs_is_not_followed_by_the_answer() {
    let (outcome, events, _) =
        streamed_call("stream_mismatch", "just talk", WorkModelToolChoice::Auto).await;
    let outcome = outcome.unwrap();
    // What streamed is the draft exactly; nothing extra is emitted at the end,
    // while the stored answer is the final result.
    assert_eq!(streamed_text(&events), "Draft answer.");
    assert!(matches!(
        &outcome.assistant[..],
        [WorkModelPart::Text(text)] if text == "Hello from the fake."
    ));
}

/// T-766: the model wrote the answer JSON as text (then gave it again as the
/// tool call); only the answer text reaches the page, once.
#[tokio::test]
async fn an_answer_written_as_json_text_streams_only_its_text_once() {
    for mode in ["stream_text_envelope", "stream_text_only"] {
        let (outcome, events, _) =
            streamed_call(mode, "just talk", WorkModelToolChoice::Auto).await;
        let outcome = outcome.unwrap();
        assert_eq!(streamed_text(&events), "Hello from the fake.", "{mode}");
        assert!(matches!(
            &outcome.assistant[..],
            [WorkModelPart::Text(text)] if text == "Hello from the fake."
        ));
    }
}

#[tokio::test]
async fn streamed_tool_calls_come_after_the_streamed_text_once() {
    let (outcome, events, _) =
        streamed_call("stream", "please FAKE_CALL", WorkModelToolChoice::Required).await;
    let outcome = outcome.unwrap();
    assert_eq!(outcome.stop, WorkModelStop::ToolUse);
    assert_eq!(streamed_text(&events), "Calling.");
    assert!(matches!(
        events.last(),
        Some((_, WorkModelEvent::ToolCall(call))) if call.name == "open_page"
    ));
}

fn fake_copy(name: &str, mode: &str) -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let program = folder
        .path()
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(FAKE, &program).unwrap();
    let mut mode_file = program.clone().into_os_string();
    mode_file.push(".mode");
    std::fs::write(mode_file, mode).unwrap();
    (folder, program)
}

#[tokio::test]
async fn scans_read_version_sign_in_and_models() {
    let missing = scan_at(CliApp::ClaudeCode, None).await;
    assert_eq!(missing.state, CliAppState::Missing);
    assert!(!missing.ready());

    let (_keep, claude) = fake_copy("claude", "");
    let status = scan_at(CliApp::ClaudeCode, Some(claude)).await;
    assert_eq!(status.state, CliAppState::Ready);
    assert_eq!(status.version.as_deref(), Some("9.8.7"));
    assert_eq!(status.models.len(), 4);

    let (_keep, claude) = fake_copy("claude", "signed_out");
    let status = scan_at(CliApp::ClaudeCode, Some(claude)).await;
    assert_eq!(status.state, CliAppState::SignInNeeded);

    let (_keep, agy) = fake_copy("agy", "");
    let status = scan_at(CliApp::Antigravity, Some(agy)).await;
    assert_eq!(status.state, CliAppState::Ready);
    let ids: Vec<_> = status
        .models
        .iter()
        .map(|model| model.id.as_str())
        .collect();
    assert_eq!(
        ids,
        ["antigravity/fake-model-high", "antigravity/fake-model-low"]
    );

    let (_keep, agy) = fake_copy("agy", "signed_out");
    let status = scan_at(CliApp::Antigravity, Some(agy)).await;
    assert_eq!(status.state, CliAppState::SignInNeeded);
    assert!(!status.models.is_empty(), "the static list stands in");

    let (_keep, opencode) = fake_copy("opencode", "");
    let status = scan_at(CliApp::OpenCode, Some(opencode)).await;
    assert_eq!(status.state, CliAppState::Unknown);
    assert_eq!(status.version.as_deref(), Some("9.8.7"));

    let (_keep, hung) = fake_copy("claude", "hang");
    let started = Instant::now();
    let status = scan_at(CliApp::ClaudeCode, Some(hung)).await;
    assert_eq!(status.version, None);
    assert!(started.elapsed() < Duration::from_secs(15));
}

/// T-935: a Claude Code model that calls an offered tool as its own (the app
/// answers "No such tool") has that call run by Zephium, at once, and the app
/// is ended instead of being waited on.
#[tokio::test]
async fn a_native_call_to_an_offered_tool_is_taken_as_the_call() {
    let started = Instant::now();
    let (outcome, events) = call(
        CliApp::ClaudeCode,
        "FAKE_NATIVE",
        WorkModelToolChoice::Auto,
        LONG,
    )
    .await;
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "the app was ended, not waited on"
    );
    let outcome = outcome.unwrap();
    assert_eq!(outcome.stop, WorkModelStop::ToolUse);
    let [WorkModelPart::Text(text), WorkModelPart::ToolCall(call)] = &outcome.assistant[..] else {
        panic!("text then the call: {:?}", outcome.assistant);
    };
    assert_eq!(text, "I'll look first.");
    assert_eq!(call.name, "open_page");
    assert_eq!(call.arguments, json!({"q": "native"}));
    assert_eq!(outcome.usage.cached_input_tokens, 20);
    assert!(matches!(events.last(), Some(WorkModelEvent::ToolCall(c)) if c.id == call.id));
}

/// T-935: with tools offered, Claude Code is told in its system text that they
/// are reached through `calls`, not as tool calls of its own; without tools
/// the system text is the request's own.
#[tokio::test]
async fn claude_code_is_told_how_to_reach_the_offered_tools() {
    let (outcome, events) = call(
        CliApp::ClaudeCode,
        "FAKE_ECHO",
        WorkModelToolChoice::Auto,
        LONG,
    )
    .await;
    outcome.unwrap();
    let [WorkModelEvent::Text(text)] = &events[..] else {
        panic!("one text event");
    };
    let echo: Value = serde_json::from_str(text).unwrap();
    let system = echo["system"].as_str().unwrap();
    assert!(system.starts_with("SYSTEM_MARKER be brief."));
    assert!(system.contains("StructuredOutput"));
    assert!(system.contains("\"calls\" array"));
    assert!(system.contains("No such tool"));

    let client = CliModelClient::new(CliApp::ClaudeCode, PathBuf::from(FAKE)).unwrap();
    let mut plain = request(CliApp::ClaudeCode, "FAKE_ECHO", WorkModelToolChoice::Auto);
    plain.tools.clear();
    let seen = Mutex::new(Vec::new());
    client
        .call(plain, &|event| {
            if !is_heartbeat(&event) {
                seen.lock().unwrap().push(event);
            }
        })
        .await
        .unwrap();
    let seen = seen.into_inner().unwrap();
    let [WorkModelEvent::Text(text)] = &seen[..] else {
        panic!("one text event");
    };
    let echo: Value = serde_json::from_str(text).unwrap();
    assert_eq!(echo["system"], "SYSTEM_MARKER be brief.");
}

/// T-937: while the app only thinks (no answer text yet), its frames reach the
/// caller as empty text events, so an idle timer counts them as activity; the
/// answer itself gains nothing from them. An app that prints nothing sends
/// none.
#[tokio::test]
async fn thinking_frames_count_as_activity_without_adding_text() {
    let (_keep, program) = fake_copy("claude", "stream_thinking");
    let client = CliModelClient::new(CliApp::ClaudeCode, program)
        .unwrap()
        .with_timeout(LONG);
    let seen = Mutex::new(Vec::new());
    let events = |event: WorkModelEvent| seen.lock().unwrap().push((Instant::now(), event));
    let outcome = client
        .call(
            request(CliApp::ClaudeCode, "just talk", WorkModelToolChoice::Auto),
            &events,
        )
        .await
        .unwrap();
    let seen = seen.into_inner().unwrap();
    let beats: Vec<Instant> = seen
        .iter()
        .filter(|(_, event)| is_heartbeat(event))
        .map(|(at, _)| *at)
        .collect();
    // About 2 s of thinking, one beat per 0.5 s at most, the first frame included.
    assert!(beats.len() >= 3, "{} sign-of-life events", beats.len());
    let silent_gap = beats.windows(2).map(|pair| pair[1] - pair[0]).max();
    assert!(silent_gap.unwrap() < Duration::from_secs(2));
    let words: Vec<_> = seen
        .iter()
        .filter_map(|(_, event)| match event {
            WorkModelEvent::Text(text) if !text.is_empty() => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(words.concat(), "Hello from the fake.");
    assert!(matches!(
        &outcome.assistant[..],
        [WorkModelPart::Text(text)] if text == "Hello from the fake."
    ));

    // An app that prints nothing at all gives the caller nothing to count.
    let (_keep, program) = fake_copy("claude", "stream_thinking");
    let client = CliModelClient::new(CliApp::ClaudeCode, program)
        .unwrap()
        .with_timeout(Duration::from_millis(1500));
    let silent = Mutex::new(0usize);
    let events = |_: WorkModelEvent| *silent.lock().unwrap() += 1;
    let result = client
        .call(
            request(CliApp::ClaudeCode, "FAKE_SLEEP", WorkModelToolChoice::Auto),
            &events,
        )
        .await;
    assert!(result.is_err());
    assert_eq!(*silent.lock().unwrap(), 0);
}
