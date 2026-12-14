<!-- dossier-format: 1 -->
# FND-182 · Fork change: batch 19 test repairs, 24h hour, editor rule, chrome shortcut probe

- kind: finding
- status: approved
- created: 2026-12-14T05:33:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-14T05:33:16+01:00 by reynan
- valid-from: 2026-12-14T05:33:16+01:00
- task: T-932
- topic: upstream-sync
- history: 2026-12-14T05:33:16+01:00 reynan via reynan-claude: created
- history: 2026-12-14T05:33:16+01:00 reynan via reynan-claude: approved
- history: 2026-12-14T06:03:52+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Batch 19 (fix/batch19, 2026-12-14). Edits to upstream files: desktop/src/lib.rs run_command logs 'chrome command: id=<id> accepted=<bool>' (kept as diagnostics: ids are registry names, never URLs); frame AddressField.svelte lets a modified Escape (Shift+Esc) pass to the chrome key handler on the address and find inputs (T-939); TodayEvents.svelte uses a two-digit hour when the time format is 24h, with domain/time exporting timeFormat; EventEditor.svelte header gets border: none (T-794). Test updates: LauncherPanel tests pass extraRows none and a new test pins the fork Ask row; ResourceHost expects Full mode and Close tool as direct header buttons. New fork test file: frame/src/app/browser/tests/ChromeShortcuts.component.test.ts. A temporary BrowserApp key probe (batch 20) was added and reverted. Merge notes: keep these on upstream merges.
