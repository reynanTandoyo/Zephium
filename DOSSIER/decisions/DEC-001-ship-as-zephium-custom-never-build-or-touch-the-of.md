<!-- dossier-format: 1 -->
# DEC-001 · Ship as Zephium Custom; never build or touch the official identity

- kind: decision
- status: approved
- created: 2026-11-26T23:34:13+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:13+01:00 by reynan
- valid-from: 2026-11-26T23:34:13+01:00
- standing: yes
- topic: build-release
- code: desktop/tauri.custom.conf.json, package.json, desktop/package.json
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: approved

## Decision

The fork ships as its own identity "Zephium Custom" (app.zephium.custom), built only with pnpm build:custom; plain pnpm build, the installed Zephium in %LOCALAPPDATA%\Zephium and its profile are never used.

## Reason

Plain pnpm build creates the official identity app.zephium, which overwrites the installed Zephium and its profile and pulls official updates.
