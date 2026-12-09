<!-- dossier-format: 1 -->
# DEC-049 · Make ContextMeter ring button circular with rounded focus ring (no square box)

- kind: decision
- status: approved
- created: 2026-12-09T21:40:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:40:48+01:00 by reynan
- valid-from: 2026-12-09T21:40:48+01:00
- topic: ai-apps
- code: frame/src/features/assist/components/ContextMeter.svelte
- history: 2026-12-09T21:40:48+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:40:48+01:00 reynan via reynan-claude: approved

## Decision

Make ContextMeter .ring-btn circular (border-radius: 999px) and use a subtle circular :focus-visible ring instead of a square outline.

## Reason

User Windows QA (2026-12-09, batch12, media_1796848815756_f6cefea9.png): ContextMeter .ring-btn uses a square focus outline that looks like a permanent box around the circular gauge.
