<!-- dossier-format: 1 -->
# DEC-021 · Zephium switches off WebView2's own password saving at all times, including when

- kind: decision
- status: approved
- created: 2026-12-01T22:18:53+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-01T22:18:53+01:00 by reynan
- valid-from: 2026-12-01T22:18:53+01:00
- task: T-192
- topic: security
- history: 2026-12-01T22:18:53+01:00 reynan via reynan-claude: created
- history: 2026-12-01T22:18:53+01:00 reynan via reynan-claude: approved

## Decision

Zephium switches off WebView2's own password saving at all times, including when no password manager is chosen

## Reason

The person does not want WebView2 to store passwords; passwords belong in a password manager extension

## Rejected

Switching it off only while a password manager extension is active
