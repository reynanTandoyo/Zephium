<!-- dossier-format: 1 -->
# FND-386 · A changed choice of block lists works only after a restart

- kind: finding
- status: approved
- created: 2026-12-29T16:41:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T16:41:16+01:00 by reynan
- valid-from: 2026-12-29T16:41:16+01:00
- task: T-1568
- topic: modes
- history: 2026-12-29T16:41:16+01:00 reynan via reynan-claude: created
- history: 2026-12-29T16:41:16+01:00 reynan via reynan-claude: approved

## Observation

Live check 2026-12-29: 115 seconds after switching a list off its rules still worked; after a restart they were gone. replace_catalog only drops the finished rules, nobody asks for new ones. Old fault, there since the lists were added; Only hide is affected too.
