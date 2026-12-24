<!-- dossier-format: 1 -->
# FND-266 · With --qa-control the float, mail and mini windows run in a second browser proce

- kind: finding
- status: approved
- created: 2026-12-24T22:32:31+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T22:32:31+01:00 by reynan
- valid-from: 2026-12-24T22:32:31+01:00
- task: T-1185
- topic: testing
- history: 2026-12-24T22:32:31+01:00 reynan via reynan-claude: created
- history: 2026-12-24T22:32:31+01:00 reynan via reynan-claude: approved

## Observation

With --qa-control the float, mail and mini windows run in a second browser process (folder panel) that is given the same debugging port as the main window and cannot open it, so the live runner sees only the main window.

## Evidence

Batch 35 live check, 2026-12-24, installed build cbacd799; screenshots of the card.
