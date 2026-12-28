//! The setup text the person copies into an outside AI app (T-1061): a
//! one-line command for the apps that take one, and the JSON for the others.
//! It names Zephium's own program, the identity and the app id. The app's key
//! is never part of it: the key stays in the credential store and the bridge
//! reads it there.
//!
//! With no area the text sets up one connection named `zephium`. With areas
//! (T-1338) it sets up one connection per area, named `zephium-<area>`, each
//! started with its own `--area`, so the app sees only that area's tools.

use std::path::Path;

use serde_json::{json, Map, Value};
use zephium_ipc::{McpServerAppKindV1, McpServerSnippetV1};
use zephium_mcp::server::policy::Area;

/// The name the app lists Zephium under when no area is given.
const SERVER_NAME: &str = "zephium";
const CLAUDE_CODE_PLACE: &str = "~/.claude.json";
const ANTIGRAVITY_PLACE: &str = "~/.gemini/antigravity/mcp_config.json";
const CLAUDE_DESKTOP_PLACE: &str = "%APPDATA%/Claude/claude_desktop_config.json";
const OTHER_PLACE: &str = "your app's MCP settings";

/// One connection the app gets: its name and the bridge's arguments.
pub(super) struct Connection {
    pub(super) name: String,
    pub(super) args: Vec<String>,
}

/// The area's name on the bridge's `--area` argument. `area_of` reads it back.
fn wire_name(area: Area) -> &'static str {
    match area {
        Area::Mail => "mail",
        Area::Calendar => "calendar",
        Area::Browse => "browser",
    }
}

/// The bridge's arguments; the `--area` pair, when there is one, comes last.
fn bridge_args(identity: &str, app_id: &str, area: Option<Area>) -> Vec<String> {
    let mut args = vec![
        "--mcp-bridge".to_owned(),
        "--identity".to_owned(),
        identity.to_owned(),
        "--app".to_owned(),
        app_id.to_owned(),
    ];
    if let Some(area) = area {
        args.push("--area".to_owned());
        args.push(wire_name(area).to_owned());
    }
    args
}

/// `zephium` alone with no area; otherwise one `zephium-<area>` per area, in
/// the order given.
pub(super) fn connections_for(identity: &str, app_id: &str, areas: &[Area]) -> Vec<Connection> {
    if areas.is_empty() {
        return vec![Connection {
            name: SERVER_NAME.to_owned(),
            args: bridge_args(identity, app_id, None),
        }];
    }
    areas
        .iter()
        .map(|&area| Connection {
            name: format!("{SERVER_NAME}-{}", wire_name(area)),
            args: bridge_args(identity, app_id, Some(area)),
        })
        .collect()
}

/// The connections as the common `mcpServers` JSON, one entry each.
fn config_json(exe: &str, connections: &[Connection]) -> String {
    let servers: Map<String, Value> = connections
        .iter()
        .map(|connection| {
            (
                connection.name.clone(),
                json!({ "command": exe, "args": connection.args }),
            )
        })
        .collect();
    let config = json!({ "mcpServers": servers });
    // A JSON value always serialises.
    serde_json::to_string_pretty(&config).unwrap_or_default()
}

/// One line per connection: `<add> <name> -- "<exe>" <arguments>`, the lines
/// joined by a newline. The path is quoted because a Windows path can hold
/// spaces; it cannot hold a double quote. The identity and the app id are
/// plain lowercase text.
fn command_lines(add: &str, exe: &str, connections: &[Connection]) -> String {
    connections
        .iter()
        .map(|connection| {
            format!(
                "{add} {} -- \"{exe}\" {}",
                connection.name,
                connection.args.join(" ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The setup for one app kind. `exe` is Zephium's own program. `areas` picks
/// one connection per area; with none, the one connection `zephium`.
pub(super) fn snippet(
    kind: McpServerAppKindV1,
    identity: &str,
    app_id: &str,
    exe: &Path,
    areas: &[Area],
) -> McpServerSnippetV1 {
    let exe = exe.to_string_lossy();
    let connections = connections_for(identity, app_id, areas);
    let (command_line, config_place, can_set_up) = match kind {
        McpServerAppKindV1::ClaudeCode => (
            Some(command_lines(
                "claude mcp add --scope user",
                &exe,
                &connections,
            )),
            CLAUDE_CODE_PLACE,
            true,
        ),
        McpServerAppKindV1::Antigravity => (
            Some(command_lines("agy mcp add", &exe, &connections)),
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
        config_json: config_json(&exe, &connections),
        config_place: config_place.to_owned(),
        can_set_up,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use zephium_mcp::server::handshake::area_of;

    const APP: &str = "0123456789abcdef01234567";
    const IDENTITY: &str = "app.zephium.custom";
    const EXE: &str = r"C:\Users\Jo Doe\AppData\Local\Zephium\zephium.exe";
    const AREAS: [Area; 3] = [Area::Mail, Area::Calendar, Area::Browse];
    /// The three connection names for all areas, sorted.
    const THREE_NAMES: [&str; 3] = ["zephium-browser", "zephium-calendar", "zephium-mail"];

    fn made(kind: McpServerAppKindV1) -> McpServerSnippetV1 {
        made_for(kind, &[])
    }

    fn made_for(kind: McpServerAppKindV1, areas: &[Area]) -> McpServerSnippetV1 {
        snippet(kind, IDENTITY, APP, &PathBuf::from(EXE), areas)
    }

    /// The `mcpServers` object of a snippet's JSON.
    fn servers(snippet: &McpServerSnippetV1) -> Map<String, Value> {
        let value: Value = serde_json::from_str(&snippet.config_json).expect("json");
        value["mcpServers"].as_object().expect("servers").clone()
    }

    /// The names of the servers, sorted.
    fn names(servers: &Map<String, Value>) -> Vec<&str> {
        let mut names: Vec<&str> = servers.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    fn args_of(server: &Value) -> Vec<&str> {
        server["args"]
            .as_array()
            .expect("args")
            .iter()
            .filter_map(Value::as_str)
            .collect()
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

    #[test]
    fn each_area_name_is_the_one_the_bridge_reads() {
        for area in AREAS {
            assert_eq!(area_of(wire_name(area)), Some(area));
        }
    }

    #[test]
    fn one_area_is_one_connection_named_for_it() {
        let cases = [
            (Area::Mail, "zephium-mail", "mail"),
            (Area::Calendar, "zephium-calendar", "calendar"),
            (Area::Browse, "zephium-browser", "browser"),
        ];
        for (area, name, wire) in cases {
            let servers = servers(&made_for(McpServerAppKindV1::Other, &[area]));
            assert_eq!(names(&servers), [name]);
            assert_eq!(servers[name]["command"], EXE);
            assert_eq!(
                args_of(&servers[name]),
                [
                    "--mcp-bridge",
                    "--identity",
                    IDENTITY,
                    "--app",
                    APP,
                    "--area",
                    wire
                ]
            );
        }
    }

    #[test]
    fn one_area_command_line_names_the_connection_and_the_area() {
        let snippet = made_for(McpServerAppKindV1::ClaudeCode, &[Area::Browse]);
        assert_eq!(
            snippet.command_line.as_deref(),
            Some(
                "claude mcp add --scope user zephium-browser -- \
                 \"C:\\Users\\Jo Doe\\AppData\\Local\\Zephium\\zephium.exe\" \
                 --mcp-bridge --identity app.zephium.custom --app 0123456789abcdef01234567 \
                 --area browser"
            )
        );
        let line = made_for(McpServerAppKindV1::Antigravity, &[Area::Mail])
            .command_line
            .expect("command");
        assert!(line.starts_with("agy mcp add zephium-mail -- \"C:\\Users\\Jo Doe"));
        assert!(line.ends_with("--area mail"));
    }

    #[test]
    fn three_areas_are_three_connections_in_the_json_and_three_command_lines() {
        for kind in [
            McpServerAppKindV1::ClaudeCode,
            McpServerAppKindV1::Antigravity,
        ] {
            let add = match kind {
                McpServerAppKindV1::Antigravity => "agy mcp add",
                _ => "claude mcp add --scope user",
            };
            let snippet = made_for(kind, &AREAS);
            let servers = servers(&snippet);
            assert_eq!(names(&servers), THREE_NAMES);
            let lines: Vec<&str> = snippet
                .command_line
                .as_deref()
                .expect("command")
                .split('\n')
                .collect();
            let expected = [
                ("zephium-mail", "mail"),
                ("zephium-calendar", "calendar"),
                ("zephium-browser", "browser"),
            ];
            assert_eq!(lines.len(), 3);
            for (line, (name, wire)) in lines.iter().zip(expected) {
                assert_eq!(
                    *line,
                    format!(
                        "{add} {name} -- \"{EXE}\" --mcp-bridge --identity {IDENTITY} \
                         --app {APP} --area {wire}"
                    )
                );
            }
        }
    }

    #[test]
    fn three_areas_give_json_entries_to_the_apps_without_a_command() {
        for kind in [McpServerAppKindV1::ClaudeDesktop, McpServerAppKindV1::Other] {
            let snippet = made_for(kind, &AREAS);
            assert_eq!(snippet.command_line, None);
            let servers = servers(&snippet);
            assert_eq!(names(&servers), THREE_NAMES);
            let cases = [
                ("zephium-mail", "mail"),
                ("zephium-calendar", "calendar"),
                ("zephium-browser", "browser"),
            ];
            for (name, wire) in cases {
                assert_eq!(args_of(&servers[name]).last(), Some(&wire));
            }
        }
    }

    #[test]
    fn no_area_text_is_unchanged_for_every_kind() {
        for kind in [
            McpServerAppKindV1::ClaudeCode,
            McpServerAppKindV1::Antigravity,
            McpServerAppKindV1::ClaudeDesktop,
            McpServerAppKindV1::Other,
        ] {
            let servers = servers(&made(kind));
            assert_eq!(names(&servers), ["zephium"]);
        }
    }
}
