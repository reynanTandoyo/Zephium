<!-- dossier-format: 1 -->
# FND-336 · With phase 2.2.0 a run without changes picks 8 of 2177 test groups in 45 s; phas

- kind: finding
- status: approved
- created: 2026-12-27T17:46:17+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-27T17:46:17+01:00 by reynan
- valid-from: 2026-12-27T17:46:17+01:00
- task: T-1296
- topic: testing
- history: 2026-12-27T17:46:17+01:00 reynan via reynan-claude: created
- history: 2026-12-27T17:46:17+01:00 reynan via reynan-claude: approved

## Observation

With phase 2.2.0 a run without changes picks 8 of 2177 test groups in 45 s; phase now builds the Rust tests with the features of the whole workspace, which brought in about 1180 tests that phase had left out before (issue 67)
