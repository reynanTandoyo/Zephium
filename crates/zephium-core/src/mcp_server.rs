//! Fork (T-989): connected outside AI apps and their activity log, stored in fork.sqlite.

use crate::ids::ProfileId;

/// Connected outside apps one profile may keep.
pub const MAX_MCP_APPS_PER_PROFILE: usize = 10;

/// Activity entries kept per profile; the oldest rows are dropped on insert.
pub const MAX_MCP_ACTIVITY_PER_PROFILE: usize = 2000;

/// Maximum UTF-8 byte length of an app label.
pub const MAX_MCP_LABEL_BYTES: usize = 64;

/// Maximum UTF-8 byte length of an internal undo operation.
pub const MAX_MCP_UNDO_BYTES: usize = 8192;

/// Maximum UTF-8 byte length of a category code such as an area, tool or result.
pub const MAX_MCP_CODE_BYTES: usize = 64;

/// What an outside app may do in one area: nothing, read, or read and change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpRight {
    Off,
    Read,
    Change,
}

impl McpRight {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Read => "read",
            Self::Change => "change",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "off" => Some(Self::Off),
            "read" => Some(Self::Read),
            "change" => Some(Self::Change),
            _ => None,
        }
    }
}

/// What an outside app may do with the browser history and downloads: nothing,
/// only after the person says yes (`Ask`), or without asking (`Allowed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpPast {
    Off,
    Ask,
    Allowed,
}

impl McpPast {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Ask => "ask",
            Self::Allowed => "allowed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "off" => Some(Self::Off),
            "ask" => Some(Self::Ask),
            "allowed" => Some(Self::Allowed),
            _ => None,
        }
    }
}

/// The kind of outside app that connected. `Other` covers any app not named here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpAppKind {
    ClaudeCode,
    ClaudeDesktop,
    Antigravity,
    Other,
}

impl McpAppKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude_code",
            Self::ClaudeDesktop => "claude_desktop",
            Self::Antigravity => "antigravity",
            Self::Other => "other",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "claude_code" => Some(Self::ClaudeCode),
            "claude_desktop" => Some(Self::ClaudeDesktop),
            "antigravity" => Some(Self::Antigravity),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// A connected outside app. The key itself is never here; it lives in the OS credential store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpApp {
    pub id: String,
    pub profile: ProfileId,
    pub kind: McpAppKind,
    pub label: String,
    pub key_check: String,
    pub mail: McpRight,
    pub calendar: McpRight,
    pub browse: McpRight,
    /// Permission for the browser history and downloads tools.
    pub past: McpPast,
    /// Unix timestamp in milliseconds when the app was connected.
    pub created_at: i64,
    /// Unix timestamp in milliseconds of the app's last call, or `None` if never used.
    pub last_used_at: Option<i64>,
}

/// One entry in the activity log. It holds categories only: never arguments,
/// mail or page text, or URLs. `undo` is an internal inverse operation of at
/// most `MAX_MCP_UNDO_BYTES`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpActivity {
    pub id: i64,
    pub profile: ProfileId,
    /// Unix timestamp in milliseconds of the call.
    pub at: i64,
    pub app_id: String,
    pub area: String,
    pub tool: String,
    pub risk: String,
    pub result: String,
    pub duration_ms: i64,
    pub undo: Option<String>,
}

/// True when `id` is a connected app's id: exactly 24 lowercase hexadecimal characters.
pub fn app_id_ok(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// True for a category code of 1 to `max` bytes of `a-z`, `0-9`, `_` and `:`.
/// The colon allows codes such as `refused:<code>`.
pub fn code_ok(text: &str, max: usize) -> bool {
    let allowed = |b: u8| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b':');
    (1..=max).contains(&text.len()) && text.bytes().all(allowed)
}

/// True for a label of 1 to `MAX_MCP_LABEL_BYTES` bytes with no control character.
pub fn label_ok(text: &str) -> bool {
    (1..=MAX_MCP_LABEL_BYTES).contains(&text.len()) && !text.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_round_trips_and_rejects_unknown_text() {
        for right in [McpRight::Off, McpRight::Read, McpRight::Change] {
            assert_eq!(McpRight::parse(right.as_str()), Some(right));
        }
        for text in ["", "Read", "read ", "write", "on"] {
            assert_eq!(McpRight::parse(text), None);
        }
    }

    #[test]
    fn past_round_trips_and_rejects_unknown_text() {
        for past in [McpPast::Off, McpPast::Ask, McpPast::Allowed] {
            assert_eq!(McpPast::parse(past.as_str()), Some(past));
        }
        for text in ["", "Ask", "ask ", "allow", "read", "on"] {
            assert_eq!(McpPast::parse(text), None);
        }
    }

    #[test]
    fn kind_round_trips_and_rejects_unknown_text() {
        for kind in [
            McpAppKind::ClaudeCode,
            McpAppKind::ClaudeDesktop,
            McpAppKind::Antigravity,
            McpAppKind::Other,
        ] {
            assert_eq!(McpAppKind::parse(kind.as_str()), Some(kind));
        }
        for text in ["", "Claude_Code", "claude-code", "cursor"] {
            assert_eq!(McpAppKind::parse(text), None);
        }
    }

    #[test]
    fn app_id_accepts_only_24_lowercase_hex() {
        assert!(app_id_ok("0123456789abcdef01234567"));
        assert!(!app_id_ok("0123456789abcdef0123456"));
        assert!(!app_id_ok("0123456789abcdef012345678"));
        assert!(!app_id_ok("0123456789ABCDEF01234567"));
        assert!(!app_id_ok("0123456789abcdef0123456g"));
    }

    #[test]
    fn code_refuses_empty_long_uppercase_and_space() {
        assert!(code_ok("refused:denied", MAX_MCP_CODE_BYTES));
        assert!(code_ok("a_b:c0", MAX_MCP_CODE_BYTES));
        assert!(!code_ok("", MAX_MCP_CODE_BYTES));
        assert!(!code_ok(
            &"a".repeat(MAX_MCP_CODE_BYTES + 1),
            MAX_MCP_CODE_BYTES
        ));
        assert!(!code_ok("Refused", MAX_MCP_CODE_BYTES));
        assert!(!code_ok("a b", MAX_MCP_CODE_BYTES));
    }

    #[test]
    fn label_refuses_empty_control_and_too_long() {
        assert!(label_ok("Claude Code"));
        assert!(!label_ok(""));
        assert!(!label_ok("a\nb"));
        assert!(label_ok(&"a".repeat(MAX_MCP_LABEL_BYTES)));
        assert!(!label_ok(&"a".repeat(MAX_MCP_LABEL_BYTES + 1)));
    }
}
