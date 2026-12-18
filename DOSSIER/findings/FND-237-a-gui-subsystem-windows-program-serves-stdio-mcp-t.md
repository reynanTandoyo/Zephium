<!-- dossier-format: 1 -->
# FND-237 · A GUI-subsystem Windows program serves stdio MCP to Claude Code and Antigravity

- kind: finding
- status: approved
- created: 2026-12-18T13:19:17+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T13:19:17+01:00 by reynan
- valid-from: 2026-12-18T13:19:17+01:00
- task: T-1047
- topic: ai-apps
- history: 2026-12-18T13:19:17+01:00 reynan via reynan-claude: created
- history: 2026-12-18T13:19:17+01:00 reynan via reynan-claude: approved

## Observation

Probe 2026-12-18: a throwaway Rust binary with #![windows_subsystem = "windows"] answering initialize/tools/list/tools/call over stdin/stdout was 'Connected' in claude mcp list (Claude Code 2.1.352) and its ping tool returned pong via claude -p; agy 1.6.0 registered it (agy mcp add) and agy -p returned pong. The T-988 plan (bridge inside zephium-desktop.exe) holds; no console sidecar needed.
