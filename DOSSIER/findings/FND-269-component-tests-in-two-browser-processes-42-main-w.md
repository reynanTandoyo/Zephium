<!-- dossier-format: 1 -->
# FND-269 · Component tests in two browser processes: 42 main window files (309 tests) took

- kind: finding
- status: approved
- created: 2026-12-25T10:32:28+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T10:32:28+01:00 by reynan
- valid-from: 2026-12-25T10:32:28+01:00
- task: T-1187
- topic: testing
- history: 2026-12-25T10:32:28+01:00 reynan via reynan-claude: created
- history: 2026-12-25T10:32:28+01:00 reynan via reynan-claude: approved

## Observation

Component tests in two browser processes: 42 main window files (309 tests) took 8.5 minutes with the finished runner while another project's tests ran beside it; one process needs 11.5 minutes alone. Same results as before. In one process every file costs 7 s of loading before its first test, 6 of the 13 minutes for all 52 files; with two processes 10 to 11 s, beside cargo 15 to 20 s.

## Evidence

target/phase-test json reports and the trial of 2026-12-25
