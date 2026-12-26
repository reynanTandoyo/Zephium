<!-- dossier-format: 1 -->
# LES-011 · Never git stash a working tree that holds another task's uncommitted work while

- kind: lesson
- status: approved
- created: 2026-12-10T09:22:26+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- task: T-694
- topic: process
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-10T09:22:26+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

Never git stash a working tree that holds another task's uncommitted work while running tests: a concurrent git process can leave the stash half applied. Commit work in progress first, or compare baselines in a separate worktree.

## Valid for

this repo on Windows with agent hooks running git

## Evidence

2026-12-10: git stash plus checkout during a baseline test hit index.lock; the stash held all T-705 work until popped by hand
