<!-- dossier-format: 1 -->
# DEC-010 · AI apps on this PC as model backends; custom endpoint stays as backup

- kind: decision
- status: approved
- created: 2026-11-26T23:34:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:14+01:00 by reynan
- valid-from: 2026-11-26T23:34:14+01:00
- task: T-0008
- standing: yes
- topic: ai-apps
- code: crates/zephium-cli-models, crates/zephium-app/src/work_models_cli.rs, desktop/src/ai_apps.rs, docs/fork-cli-models.md
- tags: ai-apps,claude-code,antigravity,byok
- related: LES-004, FND-004, FND-005, FND-009
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related LES-004
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-004
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-005
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-009

## Decision

Work and Ask Zephium use AI command-line apps on this PC (Claude Code, Antigravity) as model backends: the CLI is a model behind the Zephium tool loop, with its own tools switched off and sessions not saved. The OpenAI-compatible custom endpoint stays as the BYOK backup; built-in key providers are hidden, their code kept.

## Reason

Use the person subscriptions without API keys, without turning the CLI into the coding-agent hand-off that upstream keeps disabled.

## Rejected

(b) handing whole tasks to the CLI via work_computer/delegate.rs; (c) Zephium as an MCP server driven by the CLI.
