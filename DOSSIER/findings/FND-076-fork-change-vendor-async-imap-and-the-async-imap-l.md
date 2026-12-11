<!-- dossier-format: 1 -->
# FND-076 · Fork change: vendor/async-imap/ and the async-imap line in root [patch.crates-io] (T-165)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-165
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: `vendor/async-imap/` and the `async-imap` line in root `[patch.crates-io]` (T-165)

async-imap 0.11.3 without `pin-utils` (RUSTSEC-2026-0441); the 4 `unsafe_pinned!` accessors became safe `Pin::new` projections; see its `UPSTREAM.md`. Remove it when a released async-imap drops `pin-utils`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
