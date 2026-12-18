//! "Set up for me" for Claude Code and Antigravity (T-1063). When the person
//! clicks, the app's own `mcp add` command runs in a visible PowerShell
//! window, the same way `ai_apps.rs` runs its install commands. Zephium never
//! edits the other app's files itself, and nothing runs in the background
//! except the best-effort `mcp remove` after a disconnect, which also shows
//! its window.
//!
//! The commands are argument vectors, never one shell string built from
//! untrusted text. Only when they go to the terminal is each argument written
//! as one PowerShell single-quoted literal. The app's key is not part of any
//! of them: the bridge reads it from the credential store.
//!
//! Diagnostics lines name outcomes only, never paths, ids or keys.

use std::path::{Path, PathBuf};

use zephium_core::mcp_server::McpAppKind;
use zephium_mcp::server::keys::{app_id_ok, identity_ok};

/// The name the app lists Zephium under. The same as in `snippets.rs`.
const SERVER_NAME: &str = "zephium";
/// How long a window that closes by itself stays open to be read, in seconds.
const REMOVE_WINDOW_SECONDS: u32 = 4;

/// Why "Set up for me" did not open a terminal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SetupFault {
    /// The kind has no command (Claude Desktop, other), or a value is unsafe.
    Invalid,
    /// The AI app is not installed, or no terminal could be opened.
    Unavailable,
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

/// The command that registers Zephium's bridge in the AI app. `None` for a
/// kind without a command, or when `exe`, `identity` or `app_id` is not plain
/// text (a control character, a malformed identity or app id).
pub(super) fn add_command(
    kind: McpAppKind,
    exe: &Path,
    identity: &str,
    app_id: &str,
) -> Option<Vec<String>> {
    let exe = exe.to_str()?;
    if exe.is_empty() || exe.chars().any(char::is_control) {
        return None;
    }
    if !identity_ok(identity) || !app_id_ok(app_id) {
        return None;
    }
    let mut command = match kind {
        McpAppKind::ClaudeCode => {
            strings(&["claude", "mcp", "add", "--scope", "user", SERVER_NAME])
        }
        McpAppKind::Antigravity => strings(&["agy", "mcp", "add", SERVER_NAME]),
        McpAppKind::ClaudeDesktop | McpAppKind::Other => return None,
    };
    command.push("--".to_owned());
    command.push(exe.to_owned());
    command.extend(strings(&[
        "--mcp-bridge",
        "--identity",
        identity,
        "--app",
        app_id,
    ]));
    Some(command)
}

/// The command that removes Zephium's bridge from the AI app again.
pub(super) fn remove_command(kind: McpAppKind) -> Option<Vec<String>> {
    match kind {
        McpAppKind::ClaudeCode => Some(strings(&[
            "claude",
            "mcp",
            "remove",
            "--scope",
            "user",
            SERVER_NAME,
        ])),
        McpAppKind::Antigravity => Some(strings(&["agy", "mcp", "remove", SERVER_NAME])),
        McpAppKind::ClaudeDesktop | McpAppKind::Other => None,
    }
}

/// `command` with its program replaced by the located `program`.
fn with_program(mut command: Vec<String>, program: &Path) -> Option<Vec<String>> {
    let program = program.to_str()?;
    if program.is_empty() || program.chars().any(char::is_control) || command.is_empty() {
        return None;
    }
    command[0] = program.to_owned();
    Some(command)
}

/// One argument as a PowerShell single-quoted literal. Every character
/// PowerShell reads as a single quote is doubled, so the text cannot end the
/// literal.
fn quoted(argument: &str) -> String {
    let mut text = String::with_capacity(argument.len() + 2);
    text.push('\'');
    for character in argument.chars() {
        text.push(character);
        if matches!(
            character,
            '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}'
        ) {
            text.push(character);
        }
    }
    text.push('\'');
    text
}

/// The PowerShell text that runs `command`: the call operator, then each
/// argument as a literal.
fn script(command: &[String], keep_open: bool) -> String {
    let line = command
        .iter()
        .map(|argument| quoted(argument))
        .collect::<Vec<_>>()
        .join(" ");
    if keep_open {
        format!("& {line}")
    } else {
        format!("& {line}; Start-Sleep -Seconds {REMOVE_WINDOW_SECONDS}")
    }
}

/// `text` as PowerShell's `-EncodedCommand`: UTF-16LE in base64, so no shell
/// re-parses the text on the way.
#[cfg(any(windows, test))]
fn encoded_command(text: &str) -> String {
    use base64::Engine as _;
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Runs `text` in a new, visible PowerShell window.
#[cfg(windows)]
fn open_terminal(text: &str, keep_open: bool) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let Some(root) = std::env::var_os("SystemRoot") else {
        return false;
    };
    let shell = PathBuf::from(root)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    let mut command = std::process::Command::new(shell);
    command.arg("-NoLogo");
    if keep_open {
        command.arg("-NoExit");
    }
    command
        .args(["-EncodedCommand", &encoded_command(text)])
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .is_ok()
}

/// The fork's own features are Windows only (DEC-121): no terminal elsewhere.
#[cfg(not(windows))]
fn open_terminal(_text: &str, _keep_open: bool) -> bool {
    false
}

/// Where the AI app for `kind` is installed. A scan from this session is
/// used first; when it found nothing, the app is looked for once more, since
/// it may have been installed since.
async fn locate(kind: McpAppKind) -> Option<PathBuf> {
    #[cfg(feature = "work-product")]
    {
        use zephium_app::work_models::cli::{statuses, CliApp};
        let app = match kind {
            McpAppKind::ClaudeCode => CliApp::ClaudeCode,
            McpAppKind::Antigravity => CliApp::Antigravity,
            McpAppKind::ClaudeDesktop | McpAppKind::Other => return None,
        };
        for rescan in [false, true] {
            let found = statuses(rescan)
                .await
                .into_iter()
                .find(|status| status.app == app)
                .and_then(|status| status.path);
            if found.is_some() {
                return found;
            }
        }
        None
    }
    #[cfg(not(feature = "work-product"))]
    {
        let _ = kind;
        None
    }
}

/// Opens a visible terminal that registers Zephium in the AI app for `kind`.
pub(super) async fn set_up(
    kind: McpAppKind,
    exe: &Path,
    identity: &str,
    app_id: &str,
) -> Result<(), SetupFault> {
    let outcome = set_up_inner(kind, exe, identity, app_id).await;
    super::line(format_args!(
        "mcp: set_up kind={} result={}",
        kind.as_str(),
        match outcome {
            Ok(()) => "ok",
            Err(SetupFault::Invalid) => "no_command",
            Err(SetupFault::Unavailable) => "unavailable",
        }
    ));
    outcome
}

async fn set_up_inner(
    kind: McpAppKind,
    exe: &Path,
    identity: &str,
    app_id: &str,
) -> Result<(), SetupFault> {
    let command = add_command(kind, exe, identity, app_id).ok_or(SetupFault::Invalid)?;
    let program = locate(kind).await.ok_or(SetupFault::Unavailable)?;
    let command = with_program(command, &program).ok_or(SetupFault::Invalid)?;
    if open_terminal(&script(&command, true), true) {
        Ok(())
    } else {
        Err(SetupFault::Unavailable)
    }
}

/// Removes Zephium from the AI app for `kind` after the person disconnected
/// it. Best effort: a missing app, a missing terminal or a failing command is
/// only a diagnostics line. It never delays or fails the disconnect.
pub(super) fn remove_in_background(kind: McpAppKind) {
    let Some(command) = remove_command(kind) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let opened = match locate(kind).await {
            Some(program) => with_program(command, &program)
                .is_some_and(|command| open_terminal(&script(&command, false), false)),
            None => false,
        };
        super::line(format_args!(
            "mcp: remove_setup kind={} opened={opened}",
            kind.as_str()
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "0123456789abcdef01234567";
    const IDENTITY: &str = "app.zephium.custom";
    const EXE: &str = r"C:\Users\Jo Doe\AppData\Local\Zephium\zephium.exe";

    fn add(kind: McpAppKind) -> Option<Vec<String>> {
        add_command(kind, Path::new(EXE), IDENTITY, APP)
    }

    fn tail() -> Vec<String> {
        strings(&[
            "--",
            EXE,
            "--mcp-bridge",
            "--identity",
            IDENTITY,
            "--app",
            APP,
        ])
    }

    #[test]
    fn claude_code_arguments_keep_a_path_with_spaces_as_one_argument() {
        let mut expected = strings(&["claude", "mcp", "add", "--scope", "user", "zephium"]);
        expected.extend(tail());
        assert_eq!(add(McpAppKind::ClaudeCode), Some(expected));
        assert_eq!(
            remove_command(McpAppKind::ClaudeCode),
            Some(strings(&[
                "claude", "mcp", "remove", "--scope", "user", "zephium"
            ]))
        );
    }

    #[test]
    fn antigravity_arguments_keep_a_path_with_spaces_as_one_argument() {
        let mut expected = strings(&["agy", "mcp", "add", "zephium"]);
        expected.extend(tail());
        assert_eq!(add(McpAppKind::Antigravity), Some(expected));
        assert_eq!(
            remove_command(McpAppKind::Antigravity),
            Some(strings(&["agy", "mcp", "remove", "zephium"]))
        );
    }

    #[test]
    fn kinds_without_a_command_get_none() {
        for kind in [McpAppKind::ClaudeDesktop, McpAppKind::Other] {
            assert_eq!(add(kind), None);
            assert_eq!(remove_command(kind), None);
        }
    }

    #[test]
    fn unsafe_values_get_no_command() {
        let kind = McpAppKind::ClaudeCode;
        let exe = Path::new(EXE);
        assert_eq!(add_command(kind, exe, IDENTITY, "not-an-app-id"), None);
        assert_eq!(add_command(kind, exe, "Bad Identity", APP), None);
        assert_eq!(add_command(kind, exe, "x'; calc; '", APP), None);
        assert_eq!(
            add_command(kind, Path::new("a\nb.exe"), IDENTITY, APP),
            None
        );
        assert_eq!(add_command(kind, Path::new(""), IDENTITY, APP), None);
    }

    #[test]
    fn the_located_program_replaces_only_the_first_argument() {
        let command = add(McpAppKind::Antigravity).expect("command");
        let program = Path::new(r"C:\Users\Jo Doe\.local\bin\agy.exe");
        let found = with_program(command.clone(), program).expect("program");
        assert_eq!(found[0], r"C:\Users\Jo Doe\.local\bin\agy.exe");
        assert_eq!(found[1..], command[1..]);
        assert_eq!(with_program(Vec::new(), program), None);
        assert_eq!(with_program(command, Path::new("a\nb")), None);
    }

    #[test]
    fn every_argument_becomes_one_quoted_literal() {
        assert_eq!(quoted("plain"), "'plain'");
        assert_eq!(quoted(EXE), format!("'{EXE}'"));
        assert_eq!(quoted("it's"), "'it''s'");
        // A typographic quote ends a PowerShell literal too.
        assert_eq!(quoted("a\u{2019}b"), "'a\u{2019}\u{2019}b'");
        let command = with_program(
            add(McpAppKind::ClaudeCode).expect("command"),
            Path::new(r"C:\Tools\claude.exe"),
        )
        .expect("program");
        let text = script(&command, true);
        assert!(text.starts_with(
            r"& 'C:\Tools\claude.exe' 'mcp' 'add' '--scope' 'user' 'zephium' '--' 'C:\Users\Jo Doe"
        ));
        assert!(text.ends_with("'--app' '0123456789abcdef01234567'"));
        assert!(!text.contains("Start-Sleep"));
        assert!(script(&command, false).ends_with("; Start-Sleep -Seconds 4"));
    }

    #[test]
    fn the_terminal_text_goes_out_as_utf16_base64() {
        // "irm" as UTF-16LE.
        assert_eq!(encoded_command("irm"), "aQByAG0A");
    }

    #[test]
    fn the_command_holds_no_key() {
        let key = zephium_mcp::server::keys::AppKey::generate().expect("random");
        let hex = key.to_hex();
        for kind in [McpAppKind::ClaudeCode, McpAppKind::Antigravity] {
            let text = script(&add(kind).expect("command"), true);
            assert!(!text.contains(&hex));
        }
    }
}
