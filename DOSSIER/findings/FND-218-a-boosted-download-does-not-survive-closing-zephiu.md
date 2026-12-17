<!-- dossier-format: 1 -->
# FND-218 · A boosted download does not survive closing Zephium: its staging folder is delet

- kind: finding
- status: approved
- created: 2026-12-17T13:34:02+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T13:34:02+01:00 by reynan
- valid-from: 2026-12-17T13:34:02+01:00
- task: T-1134
- topic: modes
- history: 2026-12-17T13:34:02+01:00 reynan via reynan-claude: created
- history: 2026-12-17T13:34:02+01:00 reynan via reynan-claude: approved

## Observation

A boosted download does not survive closing Zephium: its staging folder is deleted at shutdown, and on start the restore fails (missing_file)

## Evidence

Live check 2026-12-17 build 795803c0: paused boosted go.dev zip, quit, restart: log 'boost restore failed (missing_file)'; staging folder gone
