<!-- dossier-format: 1 -->
# FND-177 · Live QA 2026-12-13 (agent): deleting a Google event that Zephium created ~15 min

- kind: finding
- status: approved
- created: 2026-12-13T22:04:35+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T22:04:35+01:00 by reynan
- valid-from: 2026-12-13T22:04:35+01:00
- task: T-820
- topic: calendar
- history: 2026-12-13T22:04:35+01:00 reynan via reynan-claude: created
- history: 2026-12-13T22:04:35+01:00 reynan via reynan-claude: approved

## Observation

Live QA 2026-12-13 (agent): deleting a Google event that Zephium created ~15 minutes earlier (two Zephium restarts in between) was refused with 'Someone else changed this event first. Sync the calendars and try again.' although nobody changed it; after Sync calendars the same delete worked. Filed as T-820.
