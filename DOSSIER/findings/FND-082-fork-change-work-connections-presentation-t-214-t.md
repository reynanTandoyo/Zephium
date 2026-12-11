<!-- dossier-format: 1 -->
# FND-082 · Fork change: Work > Connections presentation (T-214, T-219)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-214
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Work > Connections presentation (T-214, T-219)

`frame/src/features/settings/components/connections/CliRow.svelte` (found tool reads "Found on this computer", no sign-in claim, no Install button; `gh` row shows Connect or the real state of the saved GitHub server; `git` says no connection needed; `claude` opens Settings > AI), `ServerEditor.svelte` (`preset` prop, GitHub token hint), `components/sections/ConnectionsPage.svelte`, `lib/connections.ts` (`GITHUB_MCP_URL`, GitHub preset with bearer auth), tests `ConnectionsRelease` and `ConnectionsGithub`, `connections_*` keys. The upstream gate `crates/zephium-app/src/work_connections/cli.rs` stays closed

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
