<!-- dossier-format: 1 -->
# FND-281 · Installer build: the five largest crates in 8 units compile in 8m52s instead of

- kind: finding
- status: approved
- created: 2026-12-25T21:12:01+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T21:12:01+01:00 by reynan
- valid-from: 2026-12-25T21:12:01+01:00
- task: T-1191
- topic: build-release
- history: 2026-12-25T21:12:01+01:00 reynan via reynan-claude: created
- history: 2026-12-25T21:12:01+01:00 reynan via reynan-claude: approved

## Observation

Installer build: the five largest crates in 8 units compile in 8m52s instead of 12m03s; beside another project's run it still takes about 11 minutes, so the neighbour now matters more than the setting

## Evidence

phase-build.ps1, 2026-12-25; numbers in T-1191. The gain rests on one undisturbed build.
