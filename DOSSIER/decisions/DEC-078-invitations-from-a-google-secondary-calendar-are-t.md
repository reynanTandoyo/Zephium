<!-- dossier-format: 1 -->
# DEC-078 · Invitations from a Google secondary calendar are trusted by checking the mail's

- kind: decision
- status: approved
- created: 2026-12-11T22:06:37+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T22:06:37+01:00 by reynan
- valid-from: 2026-12-11T22:06:37+01:00
- task: T-749
- topic: calendar,security
- history: 2026-12-11T22:06:37+01:00 reynan via reynan-claude: created
- history: 2026-12-11T22:06:37+01:00 reynan via reynan-claude: approved

## Decision

Invitations from a Google secondary calendar are trusted by checking the mail's DKIM signature (d=google.com) in Rust; forged invitations stay refused

## Reason

reynan 2026-12-11 chose option 1 of T-749: the safest check; it adds a DKIM library (cargo-deny review needed)

## Rejected

Option 2 (trust the mail server's Authentication-Results after a per-account confirmation): forgeable when the server adds none. Option 3 (bind later updates to the first sender): weakest.
