<!-- dossier-format: 1 -->
# FND-208 · Floating card: Windows re-shows the owned float window when the owner is restore

- kind: finding
- status: approved
- created: 2026-12-17T06:33:51+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T06:33:51+01:00 by reynan
- valid-from: 2026-12-17T06:33:51+01:00
- task: T-1127
- topic: modes
- history: 2026-12-17T06:33:51+01:00 reynan via reynan-claude: created
- history: 2026-12-17T06:33:51+01:00 reynan via reynan-claude: approved

## Observation

Floating card: Windows re-shows the owned float window when the owner is restored after minimise, so an empty card comes back over the page and takes focus

## Evidence

Batch 26 live check 2026-12-17: log 'float card: closed owner-minimised' with no later 'opened', yet a visible 296x348 window of the process over the page; reproduced twice with ShowWindow minimise/restore
