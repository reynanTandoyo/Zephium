<!-- dossier-format: 1 -->
# FND-204 · Screenshot editor: hover names never show because the shared tooltip (tooltip.ts

- kind: finding
- status: approved
- created: 2026-12-16T21:38:08+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-16T21:38:08+01:00 by reynan
- valid-from: 2026-12-16T21:38:08+01:00
- task: T-1107
- topic: modes
- history: 2026-12-16T21:38:08+01:00 reynan via reynan-claude: created
- history: 2026-12-16T21:38:08+01:00 reynan via reynan-claude: approved

## Observation

Screenshot editor: hover names never show because the shared tooltip (tooltip.ts, fixed div z-index 100) is drawn under the editor overlay (z-index 900) and under showModal dialogs; the Text tool does nothing visible because its input opens unfocused at the bottom of the screen and its blur drops the empty draft.
