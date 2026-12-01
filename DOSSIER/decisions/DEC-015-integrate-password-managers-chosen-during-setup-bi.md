<!-- dossier-format: 1 -->
# DEC-015 · Integrate password managers, chosen during setup (Bitwarden, KeePass first)

- kind: decision
- status: approved
- created: 2026-12-01T20:53:19+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-01T20:53:19+01:00 by reynan
- valid-from: 2026-12-01T20:53:19+01:00
- task: T-173
- topic: security
- tags: password-manager,onboarding,bitwarden,keepass
- refined-by: DEC-016, DEC-017
- history: 2026-12-01T20:53:19+01:00 reynan via reynan-claude: created
- history: 2026-12-01T20:53:19+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — refined by DEC-016
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — refined by DEC-017

## Decision

Zephium Custom integrates password managers: setup asks which one the person uses and installs it, and all functions should work; Bitwarden (the user's own) and KeePass are the priorities, with other well-known managers offered too. Which managers, built-in password saving and native messaging on Windows are decided in T-174.

## Reason

The user uses Bitwarden and needs KeePass to work in the browser.
