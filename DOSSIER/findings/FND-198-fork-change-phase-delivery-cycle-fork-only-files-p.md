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

## Observation

Fork change: phase delivery cycle. Fork-only files: phase.toml (test/build/live-check commands), scripts/fork/phase-test.ps1 (targeted tests per DEC-068 with a pass cache in target/phase-test), scripts/fork/phase-build.ps1 (disk check, pnpm build:custom, secret lines dropped), scripts/fork/phase-live-check.ps1 (install, start, log check). Upstream edit: AGENTS.md gets the 10-line phase block (<!-- phase:begin/end -->) appended after the Fork addendum, because 'phase agents check' reads AGENTS.md only; on an upstream merge keep it at the end. Local only (not committed): .claude/settings.json and .agents/hooks.json guard hooks (.agents/ excluded in .git/info/exclude), .claude/skills/phase and .agents/skills/phase.
