<!-- dossier-format: 1 -->
# FND-207 · Screenshot editor Save never shows the save dialog on Windows; the call never re

- kind: finding
- status: approved
- created: 2026-12-17T06:33:51+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T06:33:51+01:00 by reynan
- valid-from: 2026-12-17T06:33:51+01:00
- task: T-1126
- topic: modes
- history: 2026-12-17T06:33:51+01:00 reynan via reynan-claude: created
- history: 2026-12-17T06:33:51+01:00 reynan via reynan-claude: approved

## Observation

Screenshot editor Save never shows the save dialog on Windows; the call never returns and Save stays disabled until restart

## Evidence

Batch 26 live check 2026-12-17, Zephium Custom 1.0.5 at fa63278e: two Save clicks, no dialog window for pid (EnumWindows) or #32770 on the desktop, Save button pending; save_screenshot only eprintln's its outcomes
