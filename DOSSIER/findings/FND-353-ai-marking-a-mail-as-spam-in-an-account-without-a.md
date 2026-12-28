<!-- dossier-format: 1 -->
# FND-353 · AI: marking a mail as spam in an account without a spam folder says 'not available on this computer'

- kind: finding
- status: approved
- created: 2026-12-28T10:44:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T10:44:55+01:00 by reynan
- valid-from: 2026-12-28T10:44:55+01:00
- task: T-1436
- topic: ai-apps
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved

## Observation

AI: marking a mail as spam in an account without a spam folder says 'not available on this computer'. ask_organize answers Unsupported when the account has no folder with that role, and the tool layer turns it into 'not available on this computer right now'. Archive does the same.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: account without a folder of the role junk
