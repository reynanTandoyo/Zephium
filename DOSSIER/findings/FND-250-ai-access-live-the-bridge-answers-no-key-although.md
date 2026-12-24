<!-- dossier-format: 1 -->
# FND-250 · AI access live: the bridge answers no_key although Settings stored the key, so C

- kind: finding
- status: approved
- created: 2026-12-24T17:23:37+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T17:23:37+01:00 by reynan
- valid-from: 2026-12-24T17:23:37+01:00
- task: T-1170
- topic: ai-apps
- history: 2026-12-24T17:23:37+01:00 reynan via reynan-claude: created
- history: 2026-12-24T17:23:37+01:00 reynan via reynan-claude: approved

## Observation

AI access live: the bridge answers no_key although Settings stored the key, so Claude Code cannot connect. Cause: the Windows credential target has the build prefix app.zephium-build/<identity>/ from set_windows_identity, which only the normal app start calls; the bridge reads the name without it.

## Evidence

Batch 33 live check 2026-12-24: --mcp-bridge exit 2 no_key; cmdkey lists the prefixed target; claude mcp get zephium: Failed to connect
