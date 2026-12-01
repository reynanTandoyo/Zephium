<!-- dossier-format: 1 -->
# FND-018 · Only origin/custom is left from the branch cleanup

- kind: finding
- status: approved
- created: 2026-11-26T23:35:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:27+01:00 by reynan
- valid-from: 2026-11-26T23:35:27+01:00
- task: T-074
- topic: process
- tags: git,branches,cleanup
- related: DEC-014
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related DEC-014

## Observation

Local branches cli-models and remove-account no longer exist and the Zephium-baseline and Orca preparing worktrees are gone; only origin/custom remains, fully contained in main (0 commits not in main).

## Evidence

git branch -a; git worktree list; git rev-list --left-right --count main...origin/custom = 144 0 (2026-11-26)
