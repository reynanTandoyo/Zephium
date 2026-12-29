<!-- dossier-format: 1 -->
# LES-034 · When a repair shows a saved number, also check who updates that number: unit tes

- kind: lesson
- status: approved
- created: 2026-12-28T23:18:03+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-1454
- topic: testing
- approved: 2026-12-29T20:18:34+01:00 by reynan
- valid-from: 2026-12-29T20:18:34+01:00
- history: 2026-12-28T23:18:03+01:00 reynan via reynan-claude: created
- history: 2026-12-29T20:18:34+01:00 reynan via reynan-claude: approved

## Statement

When a repair shows a saved number, also check who updates that number: unit tests of the text passed while the saved folder count stayed old after a move

## Valid for

Live checks of anything that shows saved numbers or lists in Zephium

## Evidence

T-1454: ask-long.mjs on 2026-12-28 found the old folder count that the unit tests of T-1442 had missed
