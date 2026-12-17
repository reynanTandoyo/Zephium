<!-- dossier-format: 1 -->
# FND-212 · phase 0.7.0 fixed test-changed on this repo (#14), but with no pass history its

- kind: finding
- status: approved
- created: 2026-12-17T08:35:10+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T08:35:10+01:00 by reynan
- valid-from: 2026-12-17T08:35:10+01:00
- topic: process
- history: 2026-12-17T08:35:10+01:00 reynan via reynan-claude: created
- history: 2026-12-17T08:35:10+01:00 reynan via reynan-claude: approved

## Observation

phase 0.7.0 fixed test-changed on this repo (#14), but with no pass history its first run selects all 2059 units, so switching test_cmd (DEC-120) still waits, now for phase issue #17

## Evidence

phase test-changed --dry-run 2026-12-17: 'Selected 2059 of 2059 test units, skipped 0 unchanged', all marked (new); reported as reynanTandoyo/phase#17
