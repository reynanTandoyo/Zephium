<!-- dossier-format: 1 -->
# FND-350 · Outlook: a repeating event made in Zephium is saved but never shown

- kind: finding
- status: approved
- created: 2026-12-28T10:44:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T10:44:55+01:00 by reynan
- valid-from: 2026-12-28T10:44:55+01:00
- task: T-1433
- topic: calendar
- title: Outlook: a repeating event made in Zephium shows without a name
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved
- history: 2026-12-28T10:51:54+01:00 reynan via reynan-claude: changed — field title, section Observation

## Observation

A new weekly event in an Outlook calendar shows its dates with an empty title, also after several syncs (window and AI alike). Graph sends the dates stripped and the series itself does not come with the changes, so the folding at read time (ASM-017) has no series to take the title from. The first check looked for the title and therefore said the event never appeared.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: weekly event made by the tool and by the window's own command: 0 dates after 3 syncs; single events were fine
