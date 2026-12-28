<!-- dossier-format: 1 -->
# FND-345 · Outside AI apps cannot reload, mute, group or split tabs: every call says the tab is in another Space

- kind: finding
- status: approved
- created: 2026-12-28T10:44:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T10:44:55+01:00 by reynan
- valid-from: 2026-12-28T10:44:55+01:00
- task: T-1428
- topic: ai-apps
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved

## Observation

Outside AI apps cannot reload, mute, group or split tabs: every call says the tab is in another Space. desktop/src/mcp_server/handler.rs builds the ToolRequest with space: String::new(), and tabs.rs compares the tab's Space with it, so every tab is 'away'. The text also names focus_tab, an inner name outside apps do not see.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: tab reload, mute and group from an outside test app: refused as another Space; focus and close worked
