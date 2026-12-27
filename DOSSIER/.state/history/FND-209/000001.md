<!-- dossier-format: 1 -->
# FND-209 · phase 0.6.0 test-changed cannot run in this repo: cargo metadata fails on vendor

- kind: finding
- status: approved
- created: 2026-12-17T06:35:53+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T06:35:53+01:00 by reynan
- valid-from: 2026-12-17T06:35:53+01:00
- topic: process
- history: 2026-12-17T06:35:53+01:00 reynan via reynan-claude: created
- history: 2026-12-17T06:35:53+01:00 reynan via reynan-claude: approved

## Observation

phase 0.6.0 test-changed cannot run in this repo: cargo metadata fails on vendor/async-imap (path crate, neither member nor excluded); DEC-120 switch waits for phase issue #14

## Evidence

phase test-changed --dry-run 2026-12-17 error command_failed; reported as reynanTandoyo/phase#14
