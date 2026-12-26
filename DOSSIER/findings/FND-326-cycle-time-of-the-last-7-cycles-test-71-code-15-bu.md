<!-- dossier-format: 1 -->
# FND-326 · Cycle time of the last 7 cycles: TEST 71%, CODE 15%, BUILD 10%, LIVE_TEST 4%. TE

- kind: finding
- status: approved
- created: 2026-12-26T19:28:21+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T19:28:21+01:00 by reynan
- valid-from: 2026-12-26T19:28:21+01:00
- task: T-1270
- topic: process
- history: 2026-12-26T19:28:21+01:00 reynan via reynan-claude: created
- history: 2026-12-26T19:28:21+01:00 reynan via reynan-claude: approved

## Observation

Cycle time of the last 7 cycles: TEST 71%, CODE 15%, BUILD 10%, LIVE_TEST 4%. TEST used 2.3 of 16 threads, BUILD 4.0. The first test run failed in 6 of 7 cycles; repeated runs took 109 of 331 minutes of test script time

## Evidence

phase history --all --json, 2026-12-26; frame checks 186 s in a row and 122 s together; app/browser 304 s in 2 parts and 199 s in 4, with other projects running beside it
