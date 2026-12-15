<!-- dossier-format: 1 -->
# DEC-108 · Every fix batch runs through the phase delivery cycle (CODE -> TEST -> BUILD ->

- kind: decision
- status: approved
- created: 2026-12-15T22:40:38+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T22:40:38+01:00 by reynan
- valid-from: 2026-12-15T22:40:38+01:00
- topic: process
- history: 2026-12-15T22:40:38+01:00 reynan via reynan-claude: created
- history: 2026-12-15T22:40:38+01:00 reynan via reynan-claude: approved

## Decision

Every fix batch runs through the phase delivery cycle (CODE -> TEST -> BUILD -> LIVE_TEST -> DONE) with the fork's commands: targeted tests (scripts/fork/phase-test.ps1, DEC-068), the Zephium Custom installer (phase-build.ps1) and a real install-and-start check (phase-live-check.ps1); workers start only through phase dispatch.

## Reason

reynan: 'check phase.exe in PATH? can you init that for this project'
