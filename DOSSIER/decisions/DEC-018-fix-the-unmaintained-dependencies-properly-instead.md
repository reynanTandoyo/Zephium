<!-- dossier-format: 1 -->
# DEC-018 · Fix the unmaintained dependencies properly instead of adding deny.toml exception

- kind: decision
- status: approved
- created: 2026-12-01T22:07:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-01T22:07:26+01:00 by reynan
- valid-from: 2026-12-01T22:07:26+01:00
- task: T-165
- topic: security
- history: 2026-12-01T22:07:26+01:00 reynan via reynan-claude: created
- history: 2026-12-01T22:07:26+01:00 reynan via reynan-claude: approved

## Decision

Fix the unmaintained dependencies properly instead of adding deny.toml exceptions: patch/vendor async-imap to drop pin-utils (T-165), replace rrule with the fork's own recur.rs expansion to drop chrono-tz (T-166)

## Reason

The person wants a clean cargo deny rather than more dated exceptions to track

## Rejected

Dated deny.toml exceptions for pin-utils and chrono-tz; waiting for async-imap upstream
