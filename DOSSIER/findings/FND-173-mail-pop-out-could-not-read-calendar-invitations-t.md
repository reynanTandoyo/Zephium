<!-- dossier-format: 1 -->
# FND-173 · Mail pop-out could not read calendar invitations (T-818)

- kind: finding
- status: approved
- created: 2026-12-13T18:18:58+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T18:18:58+01:00 by reynan
- valid-from: 2026-12-13T18:18:58+01:00
- task: T-818
- topic: mail
- history: 2026-12-13T18:18:58+01:00 reynan via reynan-claude: created
- history: 2026-12-13T18:18:58+01:00 reynan via reynan-claude: approved

## Observation

Live QA 2026-12-13 on Zephium Custom: an invitation mail opened in its own window showed 'This calendar invitation could not be read.' The log said: security: blocked calendar_invitation_parse from privileged webview mailwin-1. Mail commands accept the pop-out (CallerPolicy::MainOrMail), but the calendar commands the invitation card calls were main-only. Fix: the six invitation-card calendar commands use invitation_service (MainOrMail) in desktop/src/calendar.rs; all other calendar commands stay main-only.

## Evidence

zephium.log of session 1797178424820-35828; Orca accessibility tree of the Zephium Mail window.
