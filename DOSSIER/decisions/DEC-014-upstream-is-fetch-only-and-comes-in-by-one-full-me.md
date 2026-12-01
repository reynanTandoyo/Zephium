<!-- dossier-format: 1 -->
# DEC-014 · Upstream is fetch-only and comes in by one full merge in a worktree

- kind: decision
- status: approved
- created: 2026-11-26T23:34:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:14+01:00 by reynan
- valid-from: 2026-11-26T23:34:14+01:00
- standing: yes
- topic: upstream-sync,process
- tags: upstream-merge,worktree,git
- related: DEC-013, HOW-002, FND-017, FND-018, FND-019
- distinct: FND-024, DEC-003, FND-008
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-013
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related HOW-002
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related FND-017
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-024
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct DEC-003
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-008
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-018
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — related FND-019

## Decision

Upstream (zephium-browser/Zephium) is fetch-only: never push or open PRs there. Upstream changes come in as one full git merge of upstream/main in its own worktree and task branch, after the person approves, never as cherry-picks; push and PRs go to origin only with approval.

## Reason

Cherry-picking about 190 commits hits more conflicts (upstream rewrote desktop startup) and makes every later sync harder.

## Rejected

Cherry-picking selected upstream commits.
