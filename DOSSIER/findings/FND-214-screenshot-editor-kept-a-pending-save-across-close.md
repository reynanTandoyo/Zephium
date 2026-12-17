<!-- dossier-format: 1 -->
# FND-214 · Screenshot editor kept a pending Save across close and recapture in one tick (fixed in TEST)

- kind: finding
- status: approved
- created: 2026-12-17T11:29:58+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T11:29:58+01:00 by reynan
- valid-from: 2026-12-17T11:29:58+01:00
- task: T-1126
- topic: modes
- history: 2026-12-17T11:29:58+01:00 reynan via reynan-claude: created
- history: 2026-12-17T11:29:58+01:00 reynan via reynan-claude: approved

## Observation

Batch 27 TEST: the screenshot editor's session guard (T-1126) reset only on a phase change, so closing the editor and capturing again in the same tick kept a pending Save, Save disabled and the old markup in the new editor. Fixed in 5bd09be83: the screenshot store counts ended sessions (close, beginCapture) and the overlay resets on that count. Also in TEST: booster DownloadView fields made required in the bindings (679fee5a4).

## Evidence

phase run test 2 (target/plan27/test-run2.log): ScreenshotOverlay.component.test.ts 2 failures; after the fix 22/22 pass
