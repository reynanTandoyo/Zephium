<!-- dossier-format: 1 -->
# DEC-013 · Fork changes go in fork-owned files; upstream edits are minimal and listed

- kind: decision
- status: approved
- created: 2026-11-26T23:34:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:14+01:00 by reynan
- valid-from: 2026-11-26T23:34:14+01:00
- standing: yes
- topic: upstream-sync,process
- code: CLAUDE.md
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved

## Decision

Fork-only changes live in separate fork-owned files where possible; an upstream file is edited only when the change cannot live elsewhere, minimally, and every such edit is listed in the fork table in CLAUDE.md.

## Reason

Keeps upstream merges small and conflicts predictable.
