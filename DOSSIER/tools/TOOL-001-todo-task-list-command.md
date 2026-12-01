<!-- dossier-format: 1 -->
# TOOL-001 · todo task list command

- kind: tool
- status: draft
- created: 2026-11-26T23:36:10+01:00
- author: reynan
- via: reynan-claude
- type: command
- location: todo
- tags: todo,tasks,process
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags

## Purpose

Reads and changes TODO.md with locking, checks and snapshots: todo summary, next, show, claim, note, done, add.

## Usage

Always pass --agent <name> or set TODO_AGENT. In a worktree it resolves to the main checkout TODO.md unless --file TODO.md or TODO_FILE is given. Never edit TODO.md by hand.
