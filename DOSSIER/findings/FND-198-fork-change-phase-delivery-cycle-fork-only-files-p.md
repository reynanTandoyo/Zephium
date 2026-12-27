<!-- dossier-format: 1 -->
# FND-198 · Fork change: phase delivery cycle. Fork-only files: phase.toml (test/build/live-

- kind: finding
- status: approved
- created: 2026-12-15T22:40:38+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T22:40:38+01:00 by reynan
- valid-from: 2026-12-15T22:40:38+01:00
- topic: upstream-sync
- history: 2026-12-15T22:40:38+01:00 reynan via reynan-claude: created
- history: 2026-12-15T22:40:38+01:00 reynan via reynan-claude: approved
- history: 2026-12-27T02:32:01+01:00 reynan via reynan-claude: changed — section Observation
- history: 2026-12-27T04:57:51+01:00 reynan via reynan-claude: changed — section Observation
- history: 2026-12-27T19:12:37+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Fork change: phase delivery cycle (test part rewritten 2026-12-27, T-1295, DEC-120). Fork-only files: phase.toml (commands, quick checks as test_stages, test_select; clippy and rust_args carry the same cargo settings inline, because phase also runs cargo in desktop/windows-log-tests, a workspace of its own); scripts/fork/phase-test.mjs (test_cmd: phase test-changed picks and runs the tests, then bindings drift and the four vendored forks' own tests; no selection of its own); scripts/fork/phase-js.mjs (js_runner: one test file per run, Vitest or node --test, and the list of all test files); scripts/fork/fork-tests.toml (settings of the vendored forks' tests); scripts/fork/frame-check.mjs (frame checks side by side); scripts/fork/phase-test.test.mjs; scripts/fork/phase-build.ps1 (disk check, pnpm build:custom, secret lines dropped); scripts/fork/phase-live-check.ps1 (install, start, log check); scripts/fork/phase-clean.ps1 (clean_cmd, T-1274: over the 40 GB limit phase finish deletes the incremental data first, 53 to 31 GB, and the whole dev cache only when that is not enough). Deleted: phase-test.ps1, affected-tests.mjs and its test, user-folder-runner.toml, run-in-user-folder.ps1. Upstream edit: AGENTS.md gets the phase block (<!-- phase:begin/end -->) after the Fork addendum; on an upstream merge keep it at the end and refresh it with phase agents install. Local only (not committed): .claude/settings.json and .agents/hooks.json guard hooks, .claude/skills/phase and .agents/skills/phase.
