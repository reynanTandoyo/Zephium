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
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved

## Decision

Upstream (zephium-browser/Zephium) is fetch-only: never push or open PRs there. Upstream changes come in as one full git merge of upstream/main in its own worktree and task branch, after the person approves, never as cherry-picks; push and PRs go to origin only with approval.

## Reason

Cherry-picking about 190 commits hits more conflicts (upstream rewrote desktop startup) and makes every later sync harder.

## Rejected

Cherry-picking selected upstream commits.
