<!-- dossier-format: 1 -->
# FND-344 · Hover and drag on web pages are not possible for the AI in a tab of the person:

- kind: finding
- status: approved
- created: 2026-12-28T06:14:31+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T06:14:31+01:00 by reynan
- valid-from: 2026-12-28T06:14:31+01:00
- task: T-1421
- topic: ai-apps
- history: 2026-12-28T06:14:31+01:00 reynan via reynan-claude: created
- history: 2026-12-28T06:14:31+01:00 reynan via reynan-claude: approved

## Observation

Hover and drag on web pages are not possible for the AI in a tab of the person: real mouse events would do both (shown on ai-elements.html), but xtask/src/page_reader_boundary.rs forbids native input there and fixes the step kinds to five. This is a safety rule; only reynan may loosen it. Ordinary sliders work through the page script since T-1421.
