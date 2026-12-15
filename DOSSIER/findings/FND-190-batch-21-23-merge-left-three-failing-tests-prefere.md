<!-- dossier-format: 1 -->
# FND-190 · Batch 21-23 merge left three failing tests: preferences archive choices, missing

- kind: finding
- status: approved
- created: 2026-12-15T01:35:11+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T01:35:11+01:00 by reynan
- valid-from: 2026-12-15T01:35:11+01:00
- task: T-947
- topic: testing
- history: 2026-12-15T01:35:11+01:00 reynan via reynan-claude: created
- history: 2026-12-15T01:35:11+01:00 reynan via reynan-claude: approved

## Observation

Batch 21-23 merge left three failing tests: preferences archive choices, missing native_* menu labels, reader sample text 58 words under the 60-word limit

## Evidence

cargo test -p zephium-core / -p zephium-desktop 2026-12-15; fixed test values to the T-954 choices, added six native_* keys in all 13 locales, lengthened the reader sample paragraph.
