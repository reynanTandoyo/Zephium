<!-- dossier-format: 1 -->
# FND-332 · Fork change: tests run one by one through phase (vitest-one, own features, contract export)

- kind: finding
- status: approved
- created: 2026-12-27T02:32:08+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-27T02:32:08+01:00 by reynan
- valid-from: 2026-12-27T02:32:08+01:00
- task: T-1295
- tags: upstream-merge,phase
- topic: upstream-sync
- history: 2026-12-27T02:32:08+01:00 reynan via reynan-claude: created
- history: 2026-12-27T02:32:08+01:00 reynan via reynan-claude: approved

## Observation

Fork change: one test at a time for phase (T-1295). frame/vitest-one.ts and its test (fork-only), small hooks in the upstream files frame/vitest.config.ts, frame/vitest-messages.ts and frame/i18n-locales.ts: with ZEPHIUM_TEST_FILE set, Vitest prepares only what that one file uses, because phase records every file a test reads. Without the variable Vitest works as before. Upstream Cargo.toml edits: a dev-dependency of the crate on itself turns on the features its tests need (zephium-engine agentic-browser; zephium-mcp server, http, fixture; zephium-blocker-update and zephium-blocker-service official-https); zephium-mcp tests stdio and http have no required-features any more, or phase leaves them out (phase issue 64). Upstream test code: export_typescript_bindings in desktop/src/lib.rs writes a contract file only when it changed; the seed cache tests of zephium-blocker and zephium-blocker-update use the temp folder on Windows. xtask/src/page_reader_boundary.rs pins the fork's logged refusals. On an upstream merge keep all of these; upstream wins elsewhere.

## Evidence

commit ff1a4f64d and the follow-up of 2026-12-27; dry-run finds 2165 groups
