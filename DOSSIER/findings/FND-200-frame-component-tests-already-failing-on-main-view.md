<!-- dossier-format: 1 -->
# FND-200 · Frame component tests already failing on main: ViewsAndMenusSweep (old 'Zephium

- kind: finding
- status: approved
- created: 2026-12-16T05:24:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-16T05:24:14+01:00 by reynan
- valid-from: 2026-12-16T05:24:14+01:00
- task: T-1102
- topic: testing
- history: 2026-12-16T05:24:14+01:00 reynan via reynan-claude: created
- history: 2026-12-16T05:24:14+01:00 reynan via reynan-claude: approved

## Observation

Frame component tests already failing on main: ViewsAndMenusSweep (old 'Zephium AI' selector, unmocked siteBoostGet), Settings folder 48 unhandled rejections from MailAddressBook.load with a null mock answer, SemanticMedia flaky under load

## Evidence

batch 25 phase run test (3rd run) plus the same tests on an origin/main worktree, Windows, 2026-12-16
