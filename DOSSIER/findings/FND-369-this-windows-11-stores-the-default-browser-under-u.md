<!-- dossier-format: 1 -->
# FND-369 · This Windows 11 stores the default browser under UserChoiceLatest and leaves the

- kind: finding
- status: approved
- created: 2026-12-28T23:31:13+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T23:31:13+01:00 by reynan
- valid-from: 2026-12-28T23:31:13+01:00
- task: T-1456
- topic: modes
- history: 2026-12-28T23:31:13+01:00 reynan via reynan-claude: created
- history: 2026-12-28T23:31:13+01:00 reynan via reynan-claude: approved

## Observation

This Windows 11 stores the default browser under UserChoiceLatest and leaves the old UserChoice key unchanged, so Zephium's own check (UserChoice only) says it is not the default

## Evidence

Read-only check on reynan's PC, 2026-12-28: UserChoice = ChromeHTML, UserChoiceLatest and the Windows API = Zephium Custom
