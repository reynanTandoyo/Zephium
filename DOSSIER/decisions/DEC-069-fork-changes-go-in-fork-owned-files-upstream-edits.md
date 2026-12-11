<!-- dossier-format: 1 -->
# DEC-069 · Fork changes go in fork-owned files; upstream edits are minimal and recorded in

- kind: decision
- status: approved
- created: 2026-12-11T08:11:06+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:11:06+01:00 by reynan
- valid-from: 2026-12-11T08:11:06+01:00
- topic: upstream-sync
- supersedes: DEC-013
- history: 2026-12-11T08:11:06+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:11:06+01:00 reynan via reynan-claude: approved

## Decision

Fork changes go in fork-owned files; upstream edits are minimal and recorded in the dossier as Fork change findings, not in CLAUDE.md

## Reason

The fork table had grown to 77 KB of CLAUDE.md, loaded into every agent session; the file list is exact from git (git diff --name-status upstream/main...HEAD) and the why and merge notes belong in the dossier (reynan, 2026-12-11).

## Rejected

Keep the fork-owned files table in CLAUDE.md.
