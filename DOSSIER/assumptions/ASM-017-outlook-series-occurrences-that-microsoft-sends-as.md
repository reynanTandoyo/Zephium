<!-- dossier-format: 1 -->
# ASM-017 · Outlook series occurrences that Microsoft sends as separate stripped items (empt

- kind: assumption
- status: approved
- created: 2026-12-15T23:15:30+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T23:15:30+01:00 by reynan
- valid-from: 2026-12-15T23:15:30+01:00
- state: open
- task: T-982
- topic: calendar
- settle-by: T-1033 live check: the Outlook holiday weeks show each holiday once, named
- history: 2026-12-15T23:15:30+01:00 reynan via reynan-claude: created
- history: 2026-12-15T23:15:30+01:00 reynan via reynan-claude: approved

## Assumption

Outlook series occurrences that Microsoft sends as separate stripped items (empty title, UTC midnight times) are folded into their series at read time (title, details and all-day taken from the series); stored rows stay unchanged.

## Reason

T-982 planning: root cause in provider/graph.rs storing instances as own rows; folding at read time fixes cached data without a re-sync
