<!-- dossier-format: 1 -->
# FND-308 · The test script reports no covered task checks to phase, so 21 task checks ran a

- kind: finding
- status: approved
- created: 2026-12-26T08:05:24+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T08:05:24+01:00 by reynan
- valid-from: 2026-12-26T08:05:24+01:00
- task: T-1243
- topic: process
- history: 2026-12-26T08:05:24+01:00 reynan via reynan-claude: created
- history: 2026-12-26T08:05:24+01:00 reynan via reynan-claude: approved

## Observation

The test script reports no covered task checks to phase, so 21 task checks ran a second time after the same tests had passed (10 min 31 s in batch 43)

## Evidence

test43.log: deferred checks 21 run, task checks 10 min 31 s; phase-test.ps1 has no PHASE_COVERED_CHECKS_PATH
