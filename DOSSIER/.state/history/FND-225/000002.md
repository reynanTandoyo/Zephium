<!-- dossier-format: 1 -->
# FND-225 · SemanticMedia component test 'a larger observed image is sanitized' fails under

- kind: finding
- status: approved
- created: 2026-12-17T17:27:31+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T17:27:31+01:00 by reynan
- valid-from: 2026-12-17T17:27:31+01:00
- task: T-1143
- topic: testing
- history: 2026-12-17T17:27:31+01:00 reynan via reynan-claude: created
- history: 2026-12-17T17:27:31+01:00 reynan via reynan-claude: approved
- history: 2026-12-18T09:29:42+01:00 reynan via reynan-claude: changed — section Cause

## Observation

SemanticMedia component test 'a larger observed image is sanitized' fails under phase run test with refusal 9 (pixel privacy proof not clear) in 4 of 4 runs, even with 5 attempts 300 ms apart, but passes when the work folder or the file is run directly; batch 28 changed nothing in Work, the folder only runs because bindings.ts changed

## Evidence

target/plan28/test-run1..5.log; work-dir.log (528 passed); single file 10/10 passed 5 times; reason via result.r/result.f added in the test

## Cause

The difference is how the steps are started: phase runs test_cmd through cmd /D /S /C with CREATE_NO_WINDOW and stdin set to null (phase src/runner.rs shell_command). The same command, pwsh scripts/fork/phase-test.ps1 -Only frame-component:src/features/work, started from a terminal passed (528 passed, 690 s, 2026-12-18); under phase it failed 4 of 4 times. Why a console-less start leaves the privacy proof unclear (animations, pending mutations or viewport) is not yet known; T-1143 keeps the follow-up.
