<!-- dossier-format: 1 -->
# FND-278 · phase-live-check.ps1 refused the finished installer as older than HEAD because T

- kind: finding
- status: approved
- created: 2026-12-25T17:48:44+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T17:48:44+01:00 by reynan
- valid-from: 2026-12-25T17:48:44+01:00
- task: T-1193
- topic: build-release
- history: 2026-12-25T17:48:44+01:00 reynan via reynan-claude: created
- history: 2026-12-25T17:48:44+01:00 reynan via reynan-claude: approved

## Observation

phase-live-check.ps1 refused the finished installer as older than HEAD because TODO.md and DOSSIER commits came after the build

## Evidence

2026-12-25 17:43, installer 17:05, only notes changed since e027e1bd; installed by hand, log shows build=e027e1bd.
