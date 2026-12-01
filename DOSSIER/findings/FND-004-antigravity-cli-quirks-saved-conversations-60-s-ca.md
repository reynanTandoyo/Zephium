<!-- dossier-format: 1 -->
# FND-004 · Antigravity CLI quirks: saved conversations, ~60 s calls, finish-only tool

- kind: finding
- status: approved
- created: 2026-11-26T23:35:24+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:24+01:00 by reynan
- valid-from: 2026-11-26T23:35:24+01:00
- task: T-0008
- topic: ai-apps
- code: crates/zephium-cli-models
- tags: antigravity,ai-apps,cli
- related: DEC-010, FND-009
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-010
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-009

## Observation

Antigravity CLI (agy) saves a conversation file per call under %USERPROFILE%\.gemini\antigravity-cli\conversations with no flag to stop it, a call takes about 60 s, and its agent must allow only its finish tool for --json-schema to work. Screenshots are not sent to CLI models (text only).

## Evidence

T-0008 notes 2026-11-13 (live calls on this PC, agy 1.5.8)
