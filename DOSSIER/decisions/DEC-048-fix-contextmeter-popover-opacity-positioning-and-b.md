<!-- dossier-format: 1 -->
# DEC-048 · Fix ContextMeter popover opacity, positioning, and breakdown rows

- kind: decision
- status: approved
- created: 2026-12-09T21:39:49+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:39:49+01:00 by reynan
- valid-from: 2026-12-09T21:39:49+01:00
- topic: ai-apps
- code: frame/src/features/assist/components/ContextMeter.svelte, frame/src/features/assist/components/Composer.svelte
- history: 2026-12-09T21:39:49+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:39:49+01:00 reynan via reynan-claude: approved

## Decision

Give the ContextMeter popover an opaque elevated surface positioned cleanly above the composer without overlapping it, and display a clear token breakdown (e.g. Instructions & tools, Conversation/Messages, and Free) instead of an unlabeled '8.2K / 170K' row.

## Reason

User Windows QA (2026-12-09, batch12, media_1796848744934_92b44e45.png vs media_1796848760865_3e83840d.png and media_1796848770745_55a37c14.png): ContextMeter popover is transparent and overlaps the composer input, and its rows show '8.2K / 170K' with a missing label ('• 8.2K   170K') instead of a clear breakdown (e.g., Instructions & tools, Conversation/Messages, Free).
