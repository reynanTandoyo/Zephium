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
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved

## Observation

Outlook: a repeating event made in Zephium is saved but never shown. oauth_write_new does not store the new Outlook series and waits for the next sync; the expanded view then brings nothing that Zephium shows. Probably Microsoft sends the dates stripped, with only the id of the series (see ASM-017).

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: weekly event made by the tool and by the window's own command: 0 dates after 3 syncs; single events were fine
