//! Fork (T-989): IPC contract for AI apps using Zephium (the local MCP server).
//!
//! Pure data and bounded validation. Timestamps cross as decimal strings, and
//! every struct refuses unknown fields, so a frame cannot slip extra authority
//! into a typed command.

use serde::{Deserialize, Serialize};
use specta::Type;

/// Longest label an outside AI app may be shown with, in bytes.
pub const MAX_MCP_SERVER_LABEL_BYTES: usize = 64;
/// An app id is 24 lowercase hexadecimal characters.
pub const MCP_SERVER_APP_ID_LEN: usize = 24;
/// An approval id is 16 lowercase hexadecimal characters.
pub const MCP_SERVER_APPROVAL_ID_LEN: usize = 16;

/// How much an outside AI app may do in one area.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum McpServerRightV1 {
    Off,
    Read,
    Change,
}

/// What an outside AI app may do with the browser history and downloads: nothing,
/// only after the person says yes, or without asking.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum McpServerPastV1 {
    Off,
    Ask,
    Allowed,
}

/// The areas of Zephium an outside AI app can be given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum McpServerAreaV1 {
    Mail,
    Calendar,
    Browse,
}

/// Which kind of AI app connected. `Other` covers any other app that speaks MCP.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum McpServerAppKindV1 {
    ClaudeCode,
    ClaudeDesktop,
    Antigravity,
    Other,
}

/// One AI app the person connected, with what it may do in each area.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerAppV1 {
    pub id: String,
    pub kind: McpServerAppKindV1,
    pub label: String,
    pub mail: McpServerRightV1,
    pub calendar: McpServerRightV1,
    pub browse: McpServerRightV1,
    /// Permission for the browser history and downloads tools.
    pub past: McpServerPastV1,
    /// Unix timestamp in milliseconds, as a decimal string.
    pub created_at: String,
    /// Unix timestamp in milliseconds, as a decimal string; `None` until the app first calls.
    pub last_used_at: Option<String>,
    /// True while the app holds an open session with Zephium.
    pub live: bool,
}

/// The AI access state the settings screen shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerStateV1 {
    pub enabled: bool,
    pub running: bool,
    pub apps: Vec<McpServerAppV1>,
    pub live_sessions: u32,
    pub pending_approvals: u32,
}

/// A request to connect a new AI app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerConnectV1 {
    pub kind: McpServerAppKindV1,
    pub label: String,
}

impl McpServerConnectV1 {
    pub fn validate(&self) -> bool {
        label_ok(&self.label)
    }
}

/// The setup the person copies into an AI app, or that Zephium writes for them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerSnippetV1 {
    pub app_id: String,
    pub kind: McpServerAppKindV1,
    /// A one-line command, for apps that take one, such as Claude Code.
    pub command_line: Option<String>,
    pub config_json: String,
    /// Where `config_json` goes, as a readable place name.
    pub config_place: String,
    /// True when Zephium can write the setup for the person itself.
    pub can_set_up: bool,
}

/// What one connected AI app may do in each area.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerRightsV1 {
    pub app_id: String,
    pub mail: McpServerRightV1,
    pub calendar: McpServerRightV1,
    pub browse: McpServerRightV1,
    pub past: McpServerPastV1,
}

impl McpServerRightsV1 {
    pub fn validate(&self) -> bool {
        app_id_ok(&self.app_id)
    }
}

/// One line of the activity list: a call an outside AI app made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerActivityV1 {
    pub id: String,
    /// Unix timestamp in milliseconds, as a decimal string.
    pub at: String,
    pub app_label: String,
    pub area: String,
    pub tool: String,
    pub risk: String,
    pub result: String,
    pub can_undo: bool,
}

/// One labelled line shown inside an approval.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerRowV1 {
    pub label: String,
    pub value: String,
}

/// A call that waits for the person's answer before it runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerApprovalV1 {
    pub id: String,
    pub app_label: String,
    pub area: McpServerAreaV1,
    pub risk: String,
    pub label: String,
    pub rows: Vec<McpServerRowV1>,
    pub body: Option<String>,
    /// Milliseconds left before the request is refused on its own.
    pub expires_in_ms: u32,
}

/// The person's answer to one approval.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerDecisionV1 {
    pub id: String,
    pub approve: bool,
}

impl McpServerDecisionV1 {
    pub fn validate(&self) -> bool {
        hex_id_ok(&self.id, MCP_SERVER_APPROVAL_ID_LEN)
    }
}

/// A tab an outside AI app is reading or working in, and who it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct McpServerAgentTabV1 {
    pub tab: String,
    pub app_label: String,
}

/// Why a privileged AI access command was refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum McpServerErrorV1 {
    Invalid,
    Capacity,
    Private,
    NotFound,
    Unavailable,
}

fn label_ok(label: &str) -> bool {
    (1..=MAX_MCP_SERVER_LABEL_BYTES).contains(&label.len()) && !label.chars().any(char::is_control)
}

fn app_id_ok(id: &str) -> bool {
    hex_id_ok(id, MCP_SERVER_APP_ID_LEN)
}

fn hex_id_ok(id: &str, len: usize) -> bool {
    id.len() == len
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_label_is_one_to_sixty_four_bytes_without_control_characters() {
        let connect = |label: &str| McpServerConnectV1 {
            kind: McpServerAppKindV1::ClaudeCode,
            label: label.into(),
        };
        assert!(connect("Claude Code").validate());
        assert!(connect(&"a".repeat(MAX_MCP_SERVER_LABEL_BYTES)).validate());
        // 32 two-byte characters make 64 bytes: the limit counts bytes.
        assert!(connect(&"é".repeat(32)).validate());
        assert!(!connect("").validate());
        assert!(!connect(&"a".repeat(MAX_MCP_SERVER_LABEL_BYTES + 1)).validate());
        assert!(!connect(&"é".repeat(33)).validate());
        for label in [
            "bad\nlabel",
            "bad\tlabel",
            "bad\u{7}label",
            "bad\u{7f}label",
        ] {
            assert!(!connect(label).validate(), "{label:?}");
        }
    }

    #[test]
    fn rights_app_id_is_24_lowercase_hex() {
        let rights = |app_id: &str| McpServerRightsV1 {
            app_id: app_id.into(),
            mail: McpServerRightV1::Read,
            calendar: McpServerRightV1::Off,
            browse: McpServerRightV1::Change,
            past: McpServerPastV1::Ask,
        };
        assert!(rights("0123456789abcdef01234567").validate());
        for app_id in [
            "",
            "0123456789abcdef0123456",
            "0123456789abcdef012345678",
            "0123456789ABCDEF01234567",
            "0123456789abcdef0123456g",
            "0123456789abcdef0123456\n",
        ] {
            assert!(!rights(app_id).validate(), "{app_id:?}");
        }
    }

    #[test]
    fn decision_id_is_16_lowercase_hex() {
        let decision = |id: &str| McpServerDecisionV1 {
            id: id.into(),
            approve: true,
        };
        assert!(decision("0123456789abcdef").validate());
        for id in [
            "",
            "0123456789abcde",
            "0123456789abcdef0",
            "0123456789ABCDEF",
            "0123456789abcde\n",
        ] {
            assert!(!decision(id).validate(), "{id:?}");
        }
    }

    #[test]
    fn decision_refuses_an_unknown_field() {
        let id = "0123456789abcdef";
        let good = format!(r#"{{"id":"{id}","approve":true}}"#);
        assert!(serde_json::from_str::<McpServerDecisionV1>(&good).is_ok());
        let extra = format!(r#"{{"id":"{id}","approve":true,"always":true}}"#);
        assert!(serde_json::from_str::<McpServerDecisionV1>(&extra).is_err());
    }

    #[test]
    fn rights_serialise_as_snake_case_words() {
        assert_eq!(
            serde_json::to_string(&McpServerRightV1::Change).unwrap(),
            "\"change\""
        );
        assert_eq!(
            serde_json::to_string(&McpServerRightV1::Off).unwrap(),
            "\"off\""
        );
        assert_eq!(
            serde_json::to_string(&McpServerAppKindV1::ClaudeCode).unwrap(),
            "\"claude_code\""
        );
    }

    #[test]
    fn history_permission_serialises_and_refuses_unknown_words() {
        assert_eq!(
            serde_json::to_string(&McpServerPastV1::Allowed).unwrap(),
            "\"allowed\""
        );
        assert_eq!(
            serde_json::from_str::<McpServerPastV1>("\"ask\"").unwrap(),
            McpServerPastV1::Ask
        );
        assert!(serde_json::from_str::<McpServerPastV1>("\"always\"").is_err());
        let rights = r#"{"app_id":"0123456789abcdef01234567","mail":"off","calendar":"off","browse":"off","past":"off"}"#;
        assert!(serde_json::from_str::<McpServerRightsV1>(rights).is_ok());
        let missing =
            r#"{"app_id":"0123456789abcdef01234567","mail":"off","calendar":"off","browse":"off"}"#;
        assert!(serde_json::from_str::<McpServerRightsV1>(missing).is_err());
    }
}
