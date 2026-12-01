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
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: approved

## Observation

Known pre-existing failures that also fail on the pre-batch baseline 0564fa74a: 10 zephium-app Windows tests (work_files, work_personal, work_lead, export), frame component tests NewTabLook, NewTabCustomization and Tasks (T-067), and store actor / frame unit tests that time out under parallel load but pass alone (T-068). Do not count them as new regressions.

## Evidence

T-0007 and T-075 notes; upstream-merge-report.md section 3.3
