<!-- dossier-format: 1 -->
# FND-270 · Why every frame test file loaded for 7 s: Paraglide writes one module per messag

- kind: finding
- status: approved
- created: 2026-12-25T11:38:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T11:38:46+01:00 by reynan
- valid-from: 2026-12-25T11:38:46+01:00
- task: T-1188
- topic: testing
- history: 2026-12-25T11:38:46+01:00 reynan via reynan-claude: created
- history: 2026-12-25T11:38:46+01:00 reynan via reynan-claude: approved

## Observation

Why every frame test file loaded for 7 s: Paraglide writes one module per message, 5430 of the 6070 requests of an app/browser test file. frame/vitest-messages.ts (fork-only, tests only, used in frame/vitest.config.ts) serves them as one module. Loading 7 s down to 0.8 s per file; app/browser 13.4 to 7.2 min in one process, settings 12.1 to 4.9 min, all unit tests 202 to 59 s. All 466 component test files ran once in 25.6 min in two lanes: 3078 passed, 6 failed; none from this change (5 outdated welcome screen tests, T-1189; SemanticMedia fails only under load and passes alone).

## Evidence

commit d54b2aa6e, target/plan33/split/all, 2026-12-25
