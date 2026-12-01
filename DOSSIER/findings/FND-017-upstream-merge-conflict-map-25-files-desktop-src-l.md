<!-- dossier-format: 1 -->
# FND-017 · Upstream merge conflict map (25 files, desktop/src/lib.rs riskiest)

- kind: finding
- status: approved
- created: 2026-11-26T23:35:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:27+01:00 by reynan
- valid-from: 2026-11-26T23:35:27+01:00
- task: T-141
- topic: upstream-sync
- code: desktop/src/lib.rs, crates/zephium-store/src/migrations.rs, upstream-merge-report.md
- rests-on: ASM-004
- tags: upstream-merge,conflicts,desktop-lib
- refined-by: FND-019
- distinct: DEC-003
- related: DEC-013, DEC-014, FND-008
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: approved
- history: 2026-11-27T06:43:00+01:00 reynan via reynan-claude: changed — rests on ASM-004
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — refined by FND-019
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct DEC-003
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related DEC-013
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related DEC-014
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-008

## Observation

The upstream merge of 9997ed745 conflicts in 25 files: crates/zephium-account and 5 account tests (keep deleted), 13 frame/messages/*.json (keep both blocks), migrations.rs, desktop/src/lib.rs (take upstream and re-apply the ~145-line fork diff; riskiest), page_assist/agent.rs, bundle-budgets.json, Sidebar.svelte, native-events.ts. Three upstream tests import AccountDialog.svelte, which the fork renamed SettingsDialog.svelte.

## Evidence

upstream-merge-report.md section 2 (git merge-tree, 2026-11-25)
