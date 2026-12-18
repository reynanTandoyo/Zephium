<!-- dossier-format: 1 -->
# FND-242 · Where a cycle's hours go (batches 30-31)

- kind: finding
- status: approved
- created: 2026-12-18T21:00:01+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T21:00:01+01:00 by reynan
- valid-from: 2026-12-18T21:00:01+01:00
- topic: process
- history: 2026-12-18T21:00:01+01:00 reynan via reynan-claude: created
- history: 2026-12-18T21:00:01+01:00 reynan via reynan-claude: approved

## Observation

Batch 30: CODE ~1.5 h, TEST 4 runs ~2 h, BUILD 10 min, LIVE 20 min. Batch 31: CODE ~4-5 h (25 tasks, dependency chain ~8 deep), TEST first run >2 h. TEST causes: component folders in real Chromium (browser ~700 s, settings ~600 s, mail ~350 s, assist ~200 s); a one-line fix in a shared file reruns all covering folders; no fail-fast (30 min of component tests after a 1-min typecheck failure); every worker mistake surfaces only in TEST (7 of 7 batch 31 failures catchable by clippy/typecheck/unit tests); FND-043 flake; deferred task checks compile ~25 min separately. Orchestrator part: quick checks were not run by hand before phase run test.
