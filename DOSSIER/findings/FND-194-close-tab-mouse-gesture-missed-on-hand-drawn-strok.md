<!-- dossier-format: 1 -->
# FND-194 · Close-tab mouse gesture missed on hand-drawn strokes

- kind: finding
- status: approved
- created: 2026-12-15T08:59:58+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T08:59:58+01:00 by reynan
- valid-from: 2026-12-15T08:59:58+01:00
- task: T-970
- machine: windows
- topic: modes
- history: 2026-12-15T08:59:58+01:00 reynan via reynan-claude: created
- history: 2026-12-15T08:59:58+01:00 reynan via reynan-claude: approved

## Observation

reynan on 2026-12-15: mouse gestures left/right/up work; down-then-right (close tab) does not. The recogniser required an exact [Down, Right] direction list; a sideways twitch of 20 px while drawing down added extra legs. T-970 drops legs under 40 px (shortest first, rejoining neighbours) and logs every drag outcome.
