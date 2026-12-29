<!-- dossier-format: 1 -->
# FND-376 · Fork change: outside AI apps hear about a refused new window (T-1455)

- kind: finding
- status: approved
- created: 2026-12-29T03:48:40+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T03:48:40+01:00 by reynan
- valid-from: 2026-12-29T03:48:40+01:00
- task: T-1455
- topic: upstream-sync
- history: 2026-12-29T03:48:40+01:00 reynan via reynan-claude: created
- history: 2026-12-29T03:48:40+01:00 reynan via reynan-claude: approved

## Observation

Fork-only file desktop/src/mcp_server/refused_window.rs; one line in the engine sink of desktop/src/lib.rs (directly above the mailto check) and the answer in mcp_server/tools/browse_act.rs.

## Evidence

git diff 7009fab76..HEAD (cycle of 2026-12-29)
