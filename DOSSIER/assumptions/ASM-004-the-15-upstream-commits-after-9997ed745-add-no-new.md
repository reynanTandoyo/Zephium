<!-- dossier-format: 1 -->
# ASM-004 · The 15 upstream commits after 9997ed745 add no new conflicts beyond the 25 files

- kind: assumption
- status: approved
- created: 2026-11-26T23:35:29+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:29+01:00 by reynan
- valid-from: 2026-11-26T23:35:29+01:00
- state: wrong
- task: T-141
- topic: upstream-sync
- refuted: 2026-11-27T06:43:00+01:00 by reynan
- valid-until: 2026-11-27T06:43:00+01:00
- tags: upstream-merge,conflicts
- related: FND-019
- history: 2026-11-26T23:35:29+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:29+01:00 reynan via reynan-claude: approved
- history: 2026-11-27T06:43:00+01:00 reynan via reynan-claude: refuted
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-019

## Assumption

The 15 upstream commits after 9997ed745 add no new conflicts beyond the 25 files in upstream-merge-report.md.

## Reason

Only 9997ed745 was analysed with git merge-tree; the newer commits were fetched on 2026-11-26 but not analysed.

## Affects

T-141, T-142, upstream-merge-report.md

## Confirmation

git merge-tree on 2026-11-27 against upstream/main a99a6411a: one new conflicted file, frame/src/domain/voice/settings.svelte.ts (FND-019); the analysis of 9997ed745 is out of date
