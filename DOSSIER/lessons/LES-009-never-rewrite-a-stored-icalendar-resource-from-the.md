<!-- dossier-format: 1 -->
# LES-009 · Never rewrite a stored iCalendar resource from the parsed model on edit: it drop

- kind: lesson
- status: approved
- created: 2026-11-26T23:35:29+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- topic: calendar
- code: crates/zephium-calendar/src/ical/patch.rs
- tags: icalendar,caldav,patch
- related: FND-011
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-26T23:35:29+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-011
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Statement

Never rewrite a stored iCalendar resource from the parsed model on edit: it drops unmodelled properties, X- properties and parameters. Patch only the changed lines of the stored text.

## Valid for

CalDAV writes of events that came from another client

## Evidence

Review round 2 finding R2-B2, fixed by ical/patch.rs (c9d2c245b..74942cd53)
