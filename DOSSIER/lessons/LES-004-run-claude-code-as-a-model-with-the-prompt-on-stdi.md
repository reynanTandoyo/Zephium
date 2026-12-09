<!-- dossier-format: 1 -->
# LES-004 · Run Claude Code as a model with the prompt on stdin, --setting-sources "", --str

- kind: lesson
- status: approved
- created: 2026-11-26T23:35:28+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: ai-apps
- code: crates/zephium-cli-models
- tags: claude-code,ai-apps,cli
- related: DEC-010
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-26T23:35:28+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-010
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Statement

Run Claude Code as a model with the prompt on stdin, --setting-sources "", --strict-mcp-config, every built-in tool disallowed and --json-schema; do not use --bare, because it ignores the subscription login.

## Valid for

Claude Code CLI 2.1.x used as a WorkModelClient on Windows

## Evidence

docs/fork-cli-models.md; T-0008 live call returned the right tool call in 1.9 s
