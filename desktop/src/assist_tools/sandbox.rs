//! The `run_sandbox_script` tool (T-567, `docs/fork-ask-zephium.md` D12): a small
//! Python script run in the per-chat sandbox. It is off until the person turns
//! on `assist.sandbox_python` in Settings; the setting is read on every call, so
//! switching it off stops the next call at once. Its permission class is
//! `Change`, so the permission card shows the script before it runs. Python is
//! never installed or downloaded: a computer without it gets a plain sentence.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use zephium_core::work::model::WorkModelTool;
use zephium_sandbox::{Limits, RunOutput, SandboxError};
use zephium_work_composition::page_assist::app_tools::{
    cut, only_keys, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec, MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;

const TOOL: &str = "run_sandbox_script";
const SETTING: &str = "assist.sandbox_python";
/// Largest script, in bytes (the sandbox's own contract limit).
const MAX_CODE_BYTES: usize = 16 * 1024;
const DEFAULT_SECONDS: u64 = 15;
const MAX_SECONDS: u64 = 30;
const STDOUT_BYTES: usize = 32 * 1024;
const STDERR_BYTES: usize = 8 * 1024;
/// A returned file is quoted only up to this size.
const ARTIFACT_QUOTE_BYTES: usize = 8 * 1024;
/// The sentence the model gets when there is no Python (or no sandbox).
const NO_PYTHON: &str = "Python is not available on this computer.";

/// Starts one run. The desktop's sandbox is the real runner; tests use a fake,
/// so the refusal paths can be checked without starting a process.
pub(crate) trait ScriptRunner: Send + Sync {
    fn run<'a>(
        &'a self,
        session: &'a str,
        code: &'a str,
        limits: Limits,
    ) -> BoxFuture<'a, Option<Result<RunOutput, SandboxError>>>;
}

/// The runner over the desktop's one sandbox. `None` while it is not installed.
struct DesktopRunner;

impl ScriptRunner for DesktopRunner {
    fn run<'a>(
        &'a self,
        session: &'a str,
        code: &'a str,
        limits: Limits,
    ) -> BoxFuture<'a, Option<Result<RunOutput, SandboxError>>> {
        Box::pin(async move {
            let sandbox = crate::assist_sandbox::sandbox()?;
            Some(sandbox.run_python(session, code, limits).await)
        })
    }
}

/// The sandbox tool adapter.
pub(crate) struct SandboxTools {
    store: Arc<zephium_store::SqliteStore>,
    runner: Arc<dyn ScriptRunner>,
}

impl SandboxTools {
    pub(crate) fn new(store: Arc<zephium_store::SqliteStore>) -> Self {
        Self::with_runner(store, Arc::new(DesktopRunner))
    }

    fn with_runner(store: Arc<zephium_store::SqliteStore>, runner: Arc<dyn ScriptRunner>) -> Self {
        Self { store, runner }
    }

    /// Whether the person turned the sandbox on. Read at every call; anything
    /// but exactly `true` is off.
    async fn enabled(&self) -> bool {
        use zephium_core::ports::store::Store;
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || store.app_setting(SETTING).as_deref() == Some("true"))
            .await
            .unwrap_or(false)
    }
}

/// The script and its time limit, once valid.
pub(super) struct Call {
    code: String,
    seconds: u64,
}

/// One to 16,384 bytes, with no control character except a line break (`\n`)
/// and a tab. Not trimmed: the script is run as written.
fn valid_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= MAX_CODE_BYTES
        && !code
            .chars()
            .any(|ch| ch.is_control() && ch != '\n' && ch != '\t')
}

pub(super) fn parse(args: &Value) -> Result<Call, ToolRefusal> {
    if !only_keys(args, &["code", "seconds"]) {
        return Err(ToolRefusal::Invalid);
    }
    let code = args
        .get("code")
        .and_then(Value::as_str)
        .filter(|code| valid_code(code))
        .ok_or(ToolRefusal::Argument("code"))?;
    let seconds = match args.get("seconds") {
        None | Some(Value::Null) => DEFAULT_SECONDS,
        Some(value) => value
            .as_u64()
            .filter(|seconds| (1..=MAX_SECONDS).contains(seconds))
            .ok_or(ToolRefusal::Argument("seconds"))?,
    };
    Ok(Call {
        code: code.to_owned(),
        seconds,
    })
}

/// The run as text for the model: the exit state, bounded output blocks and one
/// line per file (a short UTF-8 file is quoted). At most [`MAX_RESULT_BYTES`].
fn format_output(output: &RunOutput) -> String {
    let mut text = String::new();
    if output.timed_out {
        text.push_str("timed out\n");
    } else if let Some(code) = output.exit_code {
        text.push_str(&format!("exit code: {code}\n"));
    } else {
        text.push_str("stopped\n");
    }
    if !output.stdout.is_empty() {
        text.push_str("stdout:\n");
        text.push_str(&cut(&output.stdout, STDOUT_BYTES));
        text.push('\n');
    }
    if !output.stderr.is_empty() {
        text.push_str("stderr:\n");
        text.push_str(&cut(&output.stderr, STDERR_BYTES));
        text.push('\n');
    }
    for artifact in &output.artifacts {
        text.push_str(&format!(
            "file {} ({} bytes)\n",
            artifact.name,
            artifact.bytes.len()
        ));
        if artifact.bytes.len() <= ARTIFACT_QUOTE_BYTES {
            if let Ok(content) = std::str::from_utf8(&artifact.bytes) {
                text.push_str("content:\n");
                text.push_str(content);
                text.push('\n');
            }
        }
    }
    if output.truncated {
        text.push_str("(some output or files were cut)\n");
    }
    cut(&text, MAX_RESULT_BYTES)
}

impl SandboxTools {
    /// The one tool this adapter offers: its schema, source and risk. Needs no
    /// store or app, so the contract tests read it directly.
    pub(super) fn tool_specs() -> Vec<ToolSpec> {
        vec![ToolSpec {
            def: WorkModelTool {
                name: TOOL.into(),
                description: "Runs a short Python script in a sandbox: no network and no access \
                    to the person's files. Files the script writes next to itself are returned. \
                    Use it for calculations and data work, not for anything that needs the web."
                    .into(),
                schema: json!({
                    "type": "object",
                    "properties": {
                        "code": {
                            "type": "string",
                            "minLength": 1,
                            "maxLength": MAX_CODE_BYTES,
                            "description": "The Python 3 script."
                        },
                        "seconds": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": MAX_SECONDS,
                            "description": "Time limit, 15 by default."
                        }
                    },
                    "required": ["code"],
                    "additionalProperties": false
                }),
                strict: false,
            },
            source: Source::Sandbox,
            risk: Risk::Change,
        }]
    }
}

impl AppTools for SandboxTools {
    fn specs(&self) -> Vec<ToolSpec> {
        Self::tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            if !self.enabled().await {
                return Err(ToolRefusal::Unavailable);
            }
            let call = parse(&request.args)?;
            Ok(ToolPreview {
                label: "Run a Python script in the sandbox".into(),
                rows: vec![
                    ("Time limit".into(), format!("{} seconds", call.seconds)),
                    ("Network".into(), "None".into()),
                    ("Your files".into(), "Not reachable".into()),
                ],
                body: Some(cut(&call.code, MAX_CODE_BYTES)),
                items: 1,
            })
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            if !self.enabled().await {
                return Err(ToolRefusal::Unavailable);
            }
            let call = parse(&request.args)?;
            let limits = Limits {
                wall: Duration::from_secs(call.seconds),
                ..Limits::default()
            };
            // The conversation id is the sandbox session, so the scratch folder
            // follows the chat.
            let answer = self
                .runner
                .run(&request.conversation, &call.code, limits)
                .await
                .ok_or(ToolRefusal::Unavailable)?;
            match answer {
                Ok(output) => Ok(ToolOutput {
                    content: format_output(&output),
                    undo: None,
                }),
                // A plain Ok line, so the model stops retrying.
                Err(SandboxError::PythonNotFound | SandboxError::Unavailable) => Ok(ToolOutput {
                    content: NO_PYTHON.into(),
                    undo: None,
                }),
                Err(_) => Err(ToolRefusal::Unavailable),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use zephium_core::ids::ProfileId;
    use zephium_core::ports::store::Store;
    use zephium_sandbox::Artifact;

    use super::*;

    /// Counts calls and answers with a scripted result.
    struct Fake {
        answer: Mutex<Option<Result<RunOutput, SandboxError>>>,
        calls: Mutex<Vec<(String, String, Limits)>>,
    }

    impl Fake {
        fn new(answer: Result<RunOutput, SandboxError>) -> Arc<Self> {
            Arc::new(Self {
                answer: Mutex::new(Some(answer)),
                calls: Mutex::new(Vec::new()),
            })
        }

        /// A runner with no sandbox installed: it answers `None`.
        fn absent() -> Arc<Self> {
            Arc::new(Self {
                answer: Mutex::new(None),
                calls: Mutex::new(Vec::new()),
            })
        }

        fn count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl ScriptRunner for Fake {
        fn run<'a>(
            &'a self,
            session: &'a str,
            code: &'a str,
            limits: Limits,
        ) -> BoxFuture<'a, Option<Result<RunOutput, SandboxError>>> {
            self.calls
                .lock()
                .unwrap()
                .push((session.to_owned(), code.to_owned(), limits));
            let answer = self.answer.lock().unwrap().take();
            Box::pin(async move { answer })
        }
    }

    fn output() -> RunOutput {
        RunOutput {
            exit_code: Some(0),
            stdout: "42\n".into(),
            stderr: String::new(),
            truncated: false,
            timed_out: false,
            artifacts: Vec::new(),
        }
    }

    fn store(setting: Option<&str>) -> Arc<zephium_store::SqliteStore> {
        let store = Arc::new(zephium_store::SqliteStore::in_memory().unwrap());
        if let Some(value) = setting {
            assert!(store.set_app_setting(SETTING.into(), value.into()));
        }
        store
    }

    fn tools(setting: Option<&str>, fake: &Arc<Fake>) -> SandboxTools {
        SandboxTools::with_runner(store(setting), fake.clone())
    }

    fn request(args: Value) -> ToolRequest {
        ToolRequest {
            profile: ProfileId::from(1),
            space: "space-1".into(),
            conversation: "chat-9".into(),
            name: TOOL.into(),
            args,
            done: Default::default(),
            changed: Default::default(),
        }
    }

    #[test]
    fn the_spec_is_one_closed_change_tool_of_the_sandbox_source() {
        let fake = Fake::new(Ok(output()));
        let specs = tools(None, &fake).specs();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].def.name, TOOL);
        assert_eq!(specs[0].source, Source::Sandbox);
        assert_eq!(specs[0].risk, Risk::Change);
        assert_eq!(specs[0].def.schema["additionalProperties"], json!(false));
    }

    #[tokio::test]
    async fn off_missing_or_wrongly_cased_is_unavailable_and_the_sandbox_is_never_called() {
        for setting in [
            None,
            Some("false"),
            Some("TRUE"),
            Some("True"),
            Some(" true"),
            Some(""),
        ] {
            let fake = Fake::new(Ok(output()));
            let adapter = tools(setting, &fake);
            let request = request(json!({"code": "print(1)"}));
            assert_eq!(
                adapter.preview(&request).await,
                Err(ToolRefusal::Unavailable),
                "{setting:?}"
            );
            assert_eq!(
                adapter.run(&request).await,
                Err(ToolRefusal::Unavailable),
                "{setting:?}"
            );
            assert_eq!(fake.count(), 0, "{setting:?}");
        }
    }

    #[tokio::test]
    async fn the_setting_is_checked_before_the_arguments() {
        let fake = Fake::new(Ok(output()));
        let adapter = tools(None, &fake);
        // Invalid arguments, but the sandbox is off: the answer is still Unavailable.
        let request = request(json!({"nonsense": true}));
        assert_eq!(adapter.run(&request).await, Err(ToolRefusal::Unavailable));
    }

    #[tokio::test]
    async fn a_scripted_run_becomes_bounded_text_with_exit_code_and_files() {
        // Through the tool: a huge stdout is cut by the total bound of 24 KiB.
        let fake = Fake::new(Ok(RunOutput {
            exit_code: Some(3),
            stdout: "o".repeat(40 * 1024),
            stderr: String::new(),
            truncated: true,
            timed_out: false,
            artifacts: Vec::new(),
        }));
        let adapter = tools(Some("true"), &fake);
        let content = adapter
            .run(&request(json!({"code": "print(1)"})))
            .await
            .unwrap()
            .content;
        assert!(content.starts_with("exit code: 3\nstdout:\n"));
        assert_eq!(content.len(), MAX_RESULT_BYTES);
        assert_eq!(fake.count(), 1);

        // A stderr past 8 KiB is cut at 8 KiB.
        let text = format_output(&RunOutput {
            exit_code: Some(1),
            stdout: String::new(),
            stderr: "E".repeat(9 * 1024),
            truncated: true,
            timed_out: false,
            artifacts: Vec::new(),
        });
        assert_eq!(text.matches('E').count(), STDERR_BYTES);
        assert!(text.contains("stderr:\n"));

        // The same formatter, on a result small enough to keep every part.
        let text = format_output(&RunOutput {
            exit_code: Some(0),
            stdout: "42\n".into(),
            stderr: "warn\n".into(),
            truncated: true,
            timed_out: false,
            artifacts: vec![
                Artifact {
                    name: "result.csv".into(),
                    bytes: b"a,b\n1,2\n".to_vec(),
                },
                Artifact {
                    name: "big.txt".into(),
                    bytes: vec![b'x'; 9 * 1024],
                },
                Artifact {
                    name: "blob.bin".into(),
                    bytes: vec![0xff, 0xfe, 0x00],
                },
            ],
        });
        assert!(text.starts_with("exit code: 0\n"));
        assert!(text.contains("stdout:\n42\n"));
        assert!(text.contains("stderr:\nwarn\n"));
        assert!(text.contains("file result.csv (8 bytes)\ncontent:\na,b\n1,2\n"));
        assert!(text.contains("file big.txt (9216 bytes)\n"));
        assert!(!text.contains("xxxx"), "a file over 8 KiB is not quoted");
        assert!(text.contains("file blob.bin (3 bytes)\n"));
        assert!(!text.contains('\u{fffd}'), "a non UTF-8 file is not quoted");
        assert!(text.contains("(some output or files were cut)"));
    }

    #[test]
    fn a_timeout_a_kill_and_the_total_bound_read_correctly() {
        let mut run = output();
        run.timed_out = true;
        run.exit_code = None;
        assert!(format_output(&run).starts_with("timed out\n"));
        run.timed_out = false;
        assert!(format_output(&run).starts_with("stopped\n"));
        let mut huge = output();
        huge.stdout = "é".repeat(30 * 1024);
        let text = format_output(&huge);
        assert!(text.len() <= MAX_RESULT_BYTES);
        assert!(std::str::from_utf8(text.as_bytes()).is_ok());
    }

    #[tokio::test]
    async fn bad_arguments_are_invalid_in_preview_and_run_and_never_reach_the_sandbox() {
        let fake = Fake::new(Ok(output()));
        let adapter = tools(Some("true"), &fake);
        let cases = [
            (
                json!({"code": "x".repeat(16 * 1024 + 1)}),
                ToolRefusal::Argument("code"),
            ),
            (json!({"code": ""}), ToolRefusal::Argument("code")),
            (json!({}), ToolRefusal::Argument("code")),
            (json!({"code": 5}), ToolRefusal::Argument("code")),
            (
                json!({"code": "print(1)", "seconds": 0}),
                ToolRefusal::Argument("seconds"),
            ),
            (
                json!({"code": "print(1)", "seconds": 31}),
                ToolRefusal::Argument("seconds"),
            ),
            (
                json!({"code": "print(1)", "seconds": "5"}),
                ToolRefusal::Argument("seconds"),
            ),
            (
                json!({"code": "print(1)", "seconds": 1.5}),
                ToolRefusal::Argument("seconds"),
            ),
            (json!({"code": "a\u{0}b"}), ToolRefusal::Argument("code")),
            (json!({"code": "a\rb"}), ToolRefusal::Argument("code")),
            (json!({"code": "a\u{7}b"}), ToolRefusal::Argument("code")),
            (
                json!({"code": "print(1)", "extra": 1}),
                ToolRefusal::Invalid,
            ),
            (json!([1]), ToolRefusal::Invalid),
        ];
        for (args, refusal) in cases {
            let request = request(args.clone());
            assert_eq!(adapter.preview(&request).await, Err(refusal), "{args}");
            assert_eq!(adapter.run(&request).await, Err(refusal), "{args}");
        }
        assert_eq!(fake.count(), 0);
    }

    #[tokio::test]
    async fn the_limits_of_the_contract_are_accepted() {
        let fake = Fake::new(Ok(output()));
        let adapter = tools(Some("true"), &fake);
        for args in [
            json!({"code": "x".repeat(16 * 1024)}),
            json!({"code": "a\tb\nc", "seconds": 1}),
            json!({"code": "print(1)", "seconds": 30}),
            json!({"code": "print(1)", "seconds": null}),
        ] {
            assert!(
                adapter.preview(&request(args.clone())).await.is_ok(),
                "{args}"
            );
        }
    }

    #[tokio::test]
    async fn a_missing_python_gives_the_exact_sentence_as_an_ok_line() {
        for error in [SandboxError::PythonNotFound, SandboxError::Unavailable] {
            let fake = Fake::new(Err(error));
            let adapter = tools(Some("true"), &fake);
            let output = adapter
                .run(&request(json!({"code": "print(1)"})))
                .await
                .unwrap();
            assert_eq!(output.content, "Python is not available on this computer.");
        }
        for error in [
            SandboxError::Busy,
            SandboxError::Launch,
            SandboxError::Io,
            SandboxError::BadSession,
            SandboxError::Timeout,
        ] {
            let fake = Fake::new(Err(error));
            let adapter = tools(Some("true"), &fake);
            assert_eq!(
                adapter.run(&request(json!({"code": "print(1)"}))).await,
                Err(ToolRefusal::Unavailable),
                "{error:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_missing_sandbox_is_unavailable() {
        // The desktop runner answers `None` while no sandbox is installed. The
        // global sandbox is not used here: another test of this binary sets it.
        let fake = Fake::absent();
        let adapter = tools(Some("true"), &fake);
        assert_eq!(
            adapter.run(&request(json!({"code": "print(1)"}))).await,
            Err(ToolRefusal::Unavailable)
        );
        assert_eq!(fake.count(), 1);
    }

    #[tokio::test]
    async fn the_preview_shows_the_code_and_the_conversation_is_the_session() {
        let fake = Fake::new(Ok(output()));
        let adapter = tools(Some("true"), &fake);
        let code = "import math\nprint(math.pi)\t# done";
        let preview = adapter
            .preview(&request(json!({"code": code, "seconds": 7})))
            .await
            .unwrap();
        assert_eq!(preview.body.as_deref(), Some(code));
        assert_eq!(preview.items, 1, "a script run is one change");
        assert_eq!(preview.label, "Run a Python script in the sandbox");
        assert!(preview
            .rows
            .contains(&("Time limit".into(), "7 seconds".into())));
        assert!(preview.rows.contains(&("Network".into(), "None".into())));
        assert!(preview
            .rows
            .contains(&("Your files".into(), "Not reachable".into())));
        assert_eq!(fake.count(), 0, "a preview never runs the script");

        adapter
            .run(&request(json!({"code": code, "seconds": 7})))
            .await
            .unwrap();
        let calls = fake.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "chat-9");
        assert_eq!(calls[0].1, code);
        assert_eq!(calls[0].2.wall, Duration::from_secs(7));
    }

    #[tokio::test]
    async fn the_time_limit_defaults_to_fifteen_seconds() {
        let fake = Fake::new(Ok(output()));
        let adapter = tools(Some("true"), &fake);
        adapter
            .run(&request(json!({"code": "print(1)"})))
            .await
            .unwrap();
        assert_eq!(
            fake.calls.lock().unwrap()[0].2.wall,
            Duration::from_secs(15)
        );
    }
}
