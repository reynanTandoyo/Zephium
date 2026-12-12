<!-- dossier-format: 1 -->
# FND-156 · Fork change: Ask Zephium archive, full page and model window (T-792, T-793, T-797)

- kind: finding
- status: approved
- created: 2026-12-12T22:34:03+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T22:34:03+01:00 by reynan
- valid-from: 2026-12-12T22:34:03+01:00
- task: T-792
- topic: upstream-sync
- history: 2026-12-12T22:34:03+01:00 reynan via reynan-claude: created
- history: 2026-12-12T22:34:03+01:00 reynan via reynan-claude: approved

## Observation

T-792: FORK_META v13 adds crates/zephium-store migration assist_chat_archived_v13.sql (archived column in the assist chat meta table, schema fingerprint 0xe49c_11fc_6d5e_023c; not in upstream META, LES-002); assist_meta.rs set_archived; new desktop command page_assist_archive; PageAssistPastV1.archived. Fork-only frame: assist/lib/two-step.svelte.ts, ArchiveNotice.svelte, chat-age in format.ts. T-793: BrowserPage::Ask = browser.ask (behind the AI switch, not in the command registry); fork-only AssistPage.svelte, AssistPageFrame.svelte, assist/lib/shared-session.ts. T-797: PageAssistContextV1.window_tokens; PageAssist::chats is async; unknown model window assumed 128K. Upstream edits: zephium-ipc page_assist.rs; zephium-work-composition page_assist mod/port/agent/tests; desktop page_assist.rs, work_models.rs, lib.rs (registration and ask page mapping); zephium-app api.rs and shell/tests/operations.rs; zephium-core commands.rs; frame Shell.svelte, surface.svelte.ts, preferences.svelte.ts, session/tools.svelte.ts, assist AssistPanel/Composer/Empty/HistoryView/SiteStyles/Thread.svelte, assist-session.svelte.ts, format.ts, icons.ts, index.ts.

## Evidence

Commits 085e1cc89, 6508e7b11 (merge f6e1fcafb) and 69da98552 (merge 7ce2c2025) on fix/batch17, 2026-12-12.
