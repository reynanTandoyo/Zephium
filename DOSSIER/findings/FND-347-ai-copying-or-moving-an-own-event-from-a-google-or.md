<!-- dossier-format: 1 -->
# FND-347 · AI: copying or moving an own event from a Google or Outlook calendar is refused

- kind: finding
- status: approved
- created: 2026-12-28T10:44:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T10:44:55+01:00 by reynan
- valid-from: 2026-12-28T10:44:55+01:00
- task: T-1430
- topic: ai-apps
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved

## Observation

AI: copying or moving an own event from a Google or Outlook calendar is refused. transfer_draft in calendar_more.rs refuses every event with an organizer. The refusal text does not say why.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: copy of an own Google event without guests refused
