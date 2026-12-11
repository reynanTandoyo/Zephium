<!-- dossier-format: 1 -->
# FND-077 · Fork change: crates/zephium-calendar/src/rule.rs (T-166)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-166
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: `crates/zephium-calendar/src/rule.rs` (T-166)

own RRULE generator that replaced the `rrule` crate (and with it `chrono-tz`); used by `recur.rs`. The Calendar backend row's "RRULE expansion" now means this generator

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
