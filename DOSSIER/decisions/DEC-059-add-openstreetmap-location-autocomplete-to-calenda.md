<!-- dossier-format: 1 -->
# DEC-059 · Add OpenStreetMap location autocomplete to Calendar EventEditor

- kind: decision
- status: approved
- created: 2026-12-09T21:54:19+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:54:19+01:00 by reynan
- valid-from: 2026-12-09T21:54:19+01:00
- topic: calendar
- code: frame/src/features/calendar/components/EventEditor.svelte, desktop/src/calendar.rs
- history: 2026-12-09T21:54:19+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:54:19+01:00 reynan via reynan-claude: approved

## Decision

Add debounced OpenStreetMap (Photon/Nominatim) place/address autocomplete to the Calendar EventEditor Location field via a rate-limited Rust command, showing a dropdown of matching places while keeping free-text entry.

## Reason

User Windows QA (2026-12-09, batch12): requested Google Calendar-style place/address autocomplete in the EventEditor Location field using open-source OpenStreetMap search.
