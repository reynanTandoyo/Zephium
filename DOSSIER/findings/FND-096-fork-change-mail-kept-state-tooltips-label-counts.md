<!-- dossier-format: 1 -->
# FND-096 · Fork change: Mail kept state, tooltips, label counts and folder store (T-324, T-339, T-343, T-344, T-347, T-356 to T-358...

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-324
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Mail kept state, tooltips, label counts and folder store (T-324, T-339, T-343, T-344, T-347, T-356 to T-358, T-402 to T-405, T-496)

`frame/src/features/mail/components/MailPage.svelte` (profile's kept `MailStore` via `mailStoreFor` created under `$effect.root`, hold/release, toolbar `label`+`keys`, Move trigger tooltip), `MessageList.svelte` (`store.listScroll` restore), `MailSettingsPage.svelte` (same kept store), `frame/src/domain/mail/mail.svelte.ts` (`copy`, `source`, folder actions, `isProtected`, multi-selection), tests `MailTooltips`, `ModeSwitchKeepsState`, `MailPage`, `MailSettings`, `AccountsList`, `MailCalendarPages`; `crates/zephium-mail/src/imap.rs` (`Capabilities.list_status`, combined `LIST ... RETURN (STATUS ...)` with fallback, role-only STATUS, `LIST_HEADER_FIELDS` header fetch), `engine.rs` (`label_counts`), `model.rs` (`Folder.counts_known`, `FolderCounts`), fake IMAP modes, `tests/perf_budget.rs`; `desktop/src/mail.rs` (`MailFolderV1.counts_known`, `keep_saved_counts`, background `spawn_label_counts`, one `Counts` event) and regenerated `bindings.ts`. Open risk T-534: saved Mail state is not yet cleared on private window or switch-off

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
