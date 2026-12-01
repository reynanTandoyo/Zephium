<!-- dossier-format: 1 -->
# FND-003 · Pre-existing test failures on Windows that are not regressions

- kind: finding
- status: approved
- created: 2026-11-26T23:35:24+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:24+01:00 by reynan
- valid-from: 2026-11-26T23:35:24+01:00
- task: T-067
- topic: testing
- code: crates/zephium-app, frame, crates/zephium-store
- tags: tests,windows,baseline
- refined-by: FND-027
- related: LES-003, FND-022
- distinct: FND-001
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — refined by FND-027
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related LES-003
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-001
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-022

## Observation

Known pre-existing failures that also fail on the pre-batch baseline 0564fa74a: 10 zephium-app Windows tests (work_files, work_personal, work_lead, export), frame component tests NewTabLook, NewTabCustomization and Tasks (T-067), and store actor / frame unit tests that time out under parallel load but pass alone (T-068). Do not count them as new regressions.

## Evidence

T-0007 and T-075 notes; upstream-merge-report.md section 3.3
