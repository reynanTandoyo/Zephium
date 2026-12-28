<!-- dossier-format: 1 -->
# FND-338 · Fork change: plan for the AI tools (T-1279) in docs/fork-ai-tools.md: group tool

- kind: finding
- status: approved
- created: 2026-12-27T19:37:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-27T19:37:16+01:00 by reynan
- valid-from: 2026-12-27T19:37:16+01:00
- task: T-1279
- topic: upstream-sync
- history: 2026-12-27T19:37:16+01:00 reynan via reynan-claude: created
- history: 2026-12-27T19:37:16+01:00 reynan via reynan-claude: approved
- history: 2026-12-28T01:47:24+01:00 reynan via reynan-claude: changed — section Evidence
- history: 2026-12-28T07:10:13+01:00 reynan via reynan-claude: changed — section Evidence
- history: 2026-12-28T10:54:50+01:00 reynan via reynan-claude: changed — section Evidence

## Observation

Fork change: plan for the AI tools (T-1279) in docs/fork-ai-tools.md: group tools over single inner tools, one file per family, rows beside the tool; outside AI apps keep DEC-112 (sorting without asking below the amount limit)

## Evidence

docs/fork-ai-tools.md. Built 2026-12-28 in cycle 2 (T-1276, T-1280, T-1281, T-1292). Fork-only files: crates/zephium-work-composition/src/page_assist/app_groups.rs (groups, offered, resolve); desktop/src/ai_coverage.rs and ai_coverage_commands.txt (every action and native command is sorted); desktop/src/assist_tools/contract_tests.rs (schemas, risk classes, size of the tool list) and the new adapters app_views, calendar_files, calendar_guests, calendar_more, calendar_series, downloads, mail_drafts, mail_files, mail_folders, mail_later, mail_more, mail_people, mail_rules, page_tools, saved, spaces, tabs in desktop/src/assist_tools; desktop/src/mail_ask_drafts.rs, mail_ask_files.rs, mail_ask_folders.rs, mail_ask_later.rs, mail_ask_people.rs; frame/src/features/assist/lib/tool-names.ts. A tool is opened for outside AI apps only by outside true in its row (catalog.rs entries()). The amount limit is AmountLimiter in crates/zephium-mcp/src/server/limits.rs (50 per call, 200 per hour), used by app_run.rs and mcp_server/handler.rs. New dependency: zephium-work-composition uses zephium-mcp (Cargo.lock).

Cycle 3 (2026-12-28, T-1282 to T-1289, T-1293, T-1294) filled the adapters. New fork-only files: desktop/src/mail_ask_rules.rs, mail_ask_saved.rs, mail_ask_search.rs (children of mail.rs); crates/zephium-store/src/mcp_server_past.sql (fork META v17, mcp_server_apps.past); frame/src/domain/mail/merge-list.ts; frame/src/features/settings/components/AutoSendAccounts.svelte; scripts/fork/live/pages/ai-elements.html. Edits to upstream files: the page script semantic-runtime-v1.js with semantic.rs, semantic_action.rs, semantic_runtime.rs, semantic_wire.rs in zephium-agentic (keys, date and number fields, sliders, waiting, file fields; the script is nearly at its fixed size, and after a merge run node scripts/compact-semantic-runtime.mjs and update the digest); zephium-app work_context.rs and work_context_media.rs (pdf_text for attachments); zephium-engine page_reader.rs; zephium-core preferences.rs and ports/store.rs (assist.auto_send_accounts, past permission); zephium-store actor.rs; zephium-page-assist actions.rs and prompt.rs; page_assist agent.rs, mod.rs, port.rs, readout.rs, steps.rs, tools.rs in zephium-work-composition (more_tools, Stop, amounts); desktop lib.rs, page_assist.rs, spaces.rs; frame Shell.svelte, preferences.svelte.ts, native-events.ts (events page translated and mail lists changed). A stopped tool call finishes the part that runs: run_part and PartedRun in page_assist/undo.rs. Added at the end of cycle 3: frame/src/shared/ipc/follow-event.ts (lists follow an event), frame/src/features/assist/lib/tool-text.svelte.ts (names of the tools, loaded late because of the page budget), event zephium:saved-changed in desktop/src/lib.rs, status in google.rs update_occurrence (brings a deleted date back). scripts/fork/live/checklists/ai-coverage.mjs holds the 60 everyday requests.
