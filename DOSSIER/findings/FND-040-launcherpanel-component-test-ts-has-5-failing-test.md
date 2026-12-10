<!-- dossier-format: 1 -->
# FND-040 · LauncherPanel.component.test.ts has 5 failing tests on Windows Chromium at main

- kind: finding
- status: approved
- created: 2026-12-10T09:22:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-10T09:22:26+01:00 by reynan
- valid-from: 2026-12-10T09:22:26+01:00
- task: T-694
- topic: testing
- code: frame/src/features/search/tests/LauncherPanel.component.test.ts
- history: 2026-12-10T09:22:26+01:00 reynan via reynan-claude: created
- history: 2026-12-10T09:22:26+01:00 reynan via reynan-claude: approved

## Observation

LauncherPanel.component.test.ts has 5 failing tests on Windows Chromium at main 1579a9f8d (ArrowUp runs last suggestion, bookmark keeps native place, primary+Enter opens behind, press keeps caret, actions sheet announced); they fail with and without the T-694 menu change, so they are pre-existing, not regressions.
