<!-- dossier-format: 1 -->
# FND-365 · Fork change: Ask Zephium long answers, closed panel, chat memory (T-1444)

- kind: finding
- status: approved
- created: 2026-12-28T20:55:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T20:55:16+01:00 by reynan
- valid-from: 2026-12-28T20:55:16+01:00
- task: T-1444
- topic: upstream-sync
- history: 2026-12-28T20:55:16+01:00 reynan via reynan-claude: created
- history: 2026-12-28T20:55:16+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: crates/zephium-page-assist/src/lookups.rs, page_assist/tests/{long_answers,closed_panel,lookups}.rs, frame domain/ai/ask-status.svelte.ts, dock tests/ToolShelfAsk, scripts/fork/live/checklists/ask-long.mjs. Edits: page-assist conversation.rs (MAX_BLOCKS 200, 640 KiB text), prompt.rs; page_assist agent.rs (64 calls, 100 tools, add_block may refuse, room), app_run.rs (late yes asks again), mod.rs (close no longer stops); frame conversation.ts (no own limit), ToolBlock.svelte, ToolShelf.svelte, BrowserApp.svelte; desktop mail.rs and mcp_server/tools/mail.rs (total and unread).
