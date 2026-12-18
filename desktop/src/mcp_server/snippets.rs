//! The setup text the person copies into an outside AI app (T-1061): a
//! one-line command for the apps that take one, and the JSON for the others.
//! It names Zephium's own program, the identity and the app id. The app's key
//! is never part of it: the key stays in the credential store and the bridge
//! reads it there.

use std::path::Path;

use serde_json::json;
use zephium_ipc::{McpServerAppKindV1, McpServerSnippetV1};

/// The name the app lists Zephium under.
const SERVER_NAME: &str = "zephium";
const CLAUDE_CODE_PLACE: &str = "~/.claude.json";
const ANTIGRAVITY_PLACE: &str = "~/.gemini/antigravity/mcp_config.json";
const CLAUDE_DESKTOP_PLACE: &str = "%APPDATA%/Claude/claude_desktop_config.json";
const OTHER_PLACE: &str = "your app's MCP settings";

fn args(identity: &str, app_id: &str) -> [String; 5] {
    [
        "--mcp-bridge".to_owned(),
        "--identity".to_owned(),
        identity.to_owned(),
        "--app".to_owned(),
        app_id.to_owned(),
    ]
}

/// The program and its arguments as the common `mcpServers` JSON.
fn config_json(exe: &str, args: &[String; 5]) -> String {
    let config = json!({
        "mcpServers": {
            "zephium": {
                "command": exe,
                "args": args,
            }
        }
    });
    // A JSON value always serialises.
    serde_json::to_string_pretty(&config).unwrap_or_default()
}

/// `<head> -- "<exe>" --mcp-bridge --identity <identity> --app <app id>`. The
/// path is quoted because a Windows path can hold spaces; it cannot hold a
/// double quote. The identity and the app id are plain lowercase text.
fn command_line(head: &str, exe: &str, args: &[String; 5]) -> String {
    format!("{head} -- \"{exe}\" {}", args.join(" "))
}

/// The setup for one app kind. `exe` is Zephium's own program.
pub(super) fn snippet(
    kind: McpServerAppKindV1,
    identity: &str,
    app_id: &str,
    exe: &Path,
) -> McpServerSnippetV1 {
    let exe = exe.to_string_lossy();
    let args = args(identity, app_id);
    let (command_line, config_place, can_set_up) = match kind {
        McpServerAppKindV1::ClaudeCode => (
            Some(command_line(
                &format!("claude mcp add --scope user {SERVER_NAME}"),
                &exe,
                &args,
            )),
            CLAUDE_CODE_PLACE,
            true,
        ),
        McpServerAppKindV1::Antigravity => (
            Some(command_line(
                &format!("agy mcp add {SERVER_NAME}"),
                &exe,
                &args,
            )),
            ANTIGRAVITY_PLACE,
            true,
        ),
        McpServerAppKindV1::ClaudeDesktop => (None, CLAUDE_DESKTOP_PLACE, false),
        McpServerAppKindV1::Other => (None, OTHER_PLACE, false),
    };
    McpServerSnippetV1 {
        app_id: app_id.to_owned(),
        kind,
        command_line,
        config_json: config_json(&exe, &args),
        config_place: config_place.to_owned(),
        can_set_up,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const APP: &str = "0123456789abcdef01234567";
    const IDENTITY: &str = "app.zephium.custom";
    const EXE: &str = r"C:\Users\Jo Doe\AppData\Local\Zephium\zephium.exe";

    fn made(kind: McpServerAppKindV1) -> McpServerSnippetV1 {
        snippet(kind, IDENTITY, APP, &PathBuf::from(EXE))
    }

    #[test]
    fn json_parses_back_and_keeps_a_path_with_spaces_and_backslashes() {
        let value: serde_json::Value =
            serde_json::from_str(&made(McpServerAppKindV1::Other).config_json).expect("json");
        let server = &value["mcpServers"]["zephium"];
        assert_eq!(server["command"], EXE);
        let args: Vec<&str> = server["args"]
            .as_array()
            .expect("args")
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect();
        assert_eq!(args, ["--mcp-bridge", "--identity", IDENTITY, "--app", APP]);
        assert_eq!(value["mcpServers"].as_object().map(|m| m.len()), Some(1));
    }

    #[test]
    fn claude_code_command_quotes_the_path() {
        let snippet = made(McpServerAppKindV1::ClaudeCode);
        assert_eq!(
            snippet.command_line.as_deref(),
            Some(
                "claude mcp add --scope user zephium -- \
                 \"C:\\Users\\Jo Doe\\AppData\\Local\\Zephium\\zephium.exe\" \
                 --mcp-bridge --identity app.zephium.custom --app 0123456789abcdef01234567"
            )
        );
        assert_eq!(snippet.config_place, "~/.claude.json");
        assert!(snippet.can_set_up);
    }

    #[test]
    fn antigravity_command_and_place() {
        let snippet = made(McpServerAppKindV1::Antigravity);
        let line = snippet.command_line.expect("command");
        assert!(line.starts_with("agy mcp add zephium -- \"C:\\Users\\Jo Doe"));
        assert!(line.ends_with("--app 0123456789abcdef01234567"));
        assert_eq!(
            snippet.config_place,
            "~/.gemini/antigravity/mcp_config.json"
        );
        assert!(snippet.can_set_up);
    }

    #[test]
    fn apps_without_a_command_get_json_and_a_place_only() {
        let desktop = made(McpServerAppKindV1::ClaudeDesktop);
        assert_eq!(desktop.command_line, None);
        assert_eq!(
            desktop.config_place,
            "%APPDATA%/Claude/claude_desktop_config.json"
        );
        assert!(!desktop.can_set_up);
        let other = made(McpServerAppKindV1::Other);
        assert_eq!(other.command_line, None);
        assert_eq!(other.config_place, "your app's MCP settings");
        assert!(!other.can_set_up);
        for snippet in [desktop, other] {
            assert_eq!(snippet.app_id, APP);
            assert!(snippet.config_json.contains("mcpServers"));
        }
    }
}
