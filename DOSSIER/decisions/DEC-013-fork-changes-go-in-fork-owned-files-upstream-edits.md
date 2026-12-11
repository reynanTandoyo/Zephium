<!-- dossier-format: 1 -->
# DEC-013 · Fork changes go in fork-owned files; upstream edits are minimal and listed

- kind: decision
- status: superseded
- created: 2026-11-26T23:34:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:14+01:00 by reynan
- valid-from: 2026-11-26T23:34:14+01:00
- standing: yes
- topic: upstream-sync,process
- code: CLAUDE.md
- tags: fork-table,conflicts,upstream-merge
- related: DEC-006, DEC-014, FND-017, DEC-003
- distinct: FND-019, FND-008, FND-020
- valid-until: 2026-12-11T08:11:06+01:00
- superseded-by: DEC-069
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-006
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-014
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related FND-017
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related DEC-003
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-019
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-008
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-020
- history: 2026-12-11T08:11:06+01:00 reynan via reynan-claude: superseded — by DEC-069

## Decision

Fork-only changes live in separate fork-owned files where possible; an upstream file is edited only when the change cannot live elsewhere, minimally, and every such edit is listed in the fork table in CLAUDE.md.

## Reason

Keeps upstream merges small and conflicts predictable.
