<!-- dossier-format: 1 -->
# FND-268 · Cycle time of batches 33 to 36: TEST 49%, CODE 35%, BUILD 9%, LIVE_TEST 7%. In t

- kind: finding
- status: approved
- created: 2026-12-25T09:47:50+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T09:47:50+01:00 by reynan
- valid-from: 2026-12-25T09:47:50+01:00
- task: T-1187
- topic: testing
- history: 2026-12-25T09:47:50+01:00 reynan via reynan-claude: created
- history: 2026-12-25T09:47:50+01:00 reynan via reynan-claude: approved

## Observation

Cycle time of batches 33 to 36: TEST 49%, CODE 35%, BUILD 9%, LIVE_TEST 7%. In the last batch 36 test run the app/browser component folder took 13.4 of 22 minutes, run one file after another. The per-task checks before the test command took about 12 more minutes in batch 36 and at least 13 in batch 35, mostly repeating the same tests.

## Evidence

phase journal and target/phase-test json files, 2026-12-25
