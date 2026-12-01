<!-- dossier-format: 1 -->
# DEC-006 · Fork Mail and Calendar tables move to their own database track (T-054)

- kind: decision
- status: approved
- created: 2026-11-26T23:34:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:14+01:00 by reynan
- valid-from: 2026-11-26T23:34:14+01:00
- task: T-054
- standing: yes
- topic: database,upstream-sync
- code: crates/zephium-store/src/migrations.rs, crates/zephium-store/src/mail_cache.rs, crates/zephium-store/src/calendar_cache.rs
- tags: fork-sqlite,migrations,upstream-merge
- distinct: DEC-007, FND-015, FND-012, FND-006
- related: DEC-013, FND-020, FND-021, LES-002, ASM-001
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct DEC-007
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct FND-015
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-013
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-020
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-021
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related LES-002
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related ASM-001
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-012
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-006

## Decision

The fork Mail and Calendar tables get their own database file with their own migration list and version counter (fork v1-v4 = old META v29-v32). Existing profiles at fork META v29-v32 are converted once with all rows kept, and the official META list stays identical to upstream.

## Reason

Upstream added its own META v29 (1606e7987, work_composer_drafts); the fork steps in the upstream-owned migrations.rs collide, and the strict schema check would refuse profiles.

## Rejected

Fork first, upstream appended (upstream v29 renumbered as fork v33): smaller now, but every later upstream step must be renumbered.
