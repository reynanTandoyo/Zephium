<!-- dossier-format: 1 -->
# FND-209 · phase 0.6.0 test-changed cannot run in this repo: cargo metadata fails on vendor

- kind: finding
- status: retired
- created: 2026-12-17T06:35:53+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T06:35:53+01:00 by reynan
- valid-from: 2026-12-17T06:35:53+01:00
- topic: process
- valid-until: 2026-12-27T19:27:17+01:00
- retired-reason: Fixed in phase 0.7.0 (issue 14); the tests run through phase test-changed since 2026-12-27 (T-1295).
- history: 2026-12-17T06:35:53+01:00 reynan via reynan-claude: created
- history: 2026-12-17T06:35:53+01:00 reynan via reynan-claude: approved
- history: 2026-12-27T19:27:17+01:00 reynan via reynan-claude: retired — Fixed in phase 0.7.0 (issue 14); the tests run through phase test-changed since 2026-12-27 (T-1295).

## Observation

phase 0.6.0 test-changed cannot run in this repo: cargo metadata fails on vendor/async-imap (path crate, neither member nor excluded); DEC-120 switch waits for phase issue #14

## Evidence

phase test-changed --dry-run 2026-12-17 error command_failed; reported as reynanTandoyo/phase#14
