<!-- dossier-format: 1 -->
# FND-335 · Fork change: test files that fit phase (T-1296)

- kind: finding
- status: approved
- created: 2026-12-27T16:07:50+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-27T16:07:50+01:00 by reynan
- valid-from: 2026-12-27T16:07:50+01:00
- task: T-1296
- topic: upstream-sync
- history: 2026-12-27T16:07:50+01:00 reynan via reynan-claude: created
- history: 2026-12-27T16:07:50+01:00 reynan via reynan-claude: approved

## Observation

Fork-only tests split by topic with shared setup files: Settings InterfaceScale (4 files, scale-native, scale-page), mail menus (3 files, menu-native, menu-page), calendar page (3 files, calendar-native, calendar-page). Upstream file edited: crates/zephium-agentic/src/provider_transport/decision/tests.rs names two fixtures by a plain relative path in place of concat!(env!()), because phase cannot follow a computed path and then runs the doc tests of every crate above it each time. On a merge conflict keep the plain path. Waiting until the page is still in place of a fixed time was measured and dropped: 316 ms against 160 ms in Settings, 5 of 46 s saved in AskEveryMode. phase-test.mjs keeps its own report of covered task checks, because phase does not cover a check with a test name filter.
