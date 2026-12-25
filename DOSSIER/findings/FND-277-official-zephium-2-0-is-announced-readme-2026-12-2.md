<!-- dossier-format: 1 -->
# FND-277 · Official Zephium 2.0 is announced (README, 2026-12-24: 'in the next few days') a

- kind: finding
- status: approved
- created: 2026-12-25T17:25:57+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T17:25:57+01:00 by reynan
- valid-from: 2026-12-25T17:25:57+01:00
- task: T-1192
- topic: upstream-sync
- history: 2026-12-25T17:25:57+01:00 reynan via reynan-claude: created
- history: 2026-12-25T17:25:57+01:00 reynan via reynan-claude: approved

## Observation

Official Zephium 2.0 is announced (README, 2026-12-24: 'in the next few days') and its code is public in upstream/next: the whole interface is rewritten with GPUI, the frame folder (Svelte, 1,805 files) is gone. It cannot be merged into the fork; only single fixes in shared crates (blocker, engine, webext) could still be carried over by hand

## Evidence

Read-only 2026-12-25: upstream/next 241698587, 854 commits beyond upstream/main, about 5,000 files changed; upstream/main 187420b5c.
