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

## Observation

SemanticMedia component test 'a larger observed image is sanitized' fails under phase run test with refusal 9 (pixel privacy proof not clear) in 4 of 4 runs, even with 5 attempts 300 ms apart, but passes when the work folder or the file is run directly; batch 28 changed nothing in Work, the folder only runs because bindings.ts changed

## Evidence

target/plan28/test-run1..5.log; work-dir.log (528 passed); single file 10/10 passed 5 times; reason via result.r/result.f added in the test
