<!-- dossier-format: 1 -->
# LES-009 · Never rewrite a stored iCalendar resource from the parsed model on edit: it drop

- kind: lesson
- status: draft
- created: 2026-11-26T23:35:29+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- topic: calendar
- code: crates/zephium-calendar/src/ical/patch.rs
- history: 2026-11-26T23:35:29+01:00 reynan via reynan-claude: created

## Statement

Never rewrite a stored iCalendar resource from the parsed model on edit: it drops unmodelled properties, X- properties and parameters. Patch only the changed lines of the stored text.

## Valid for

CalDAV writes of events that came from another client

## Evidence

Review round 2 finding R2-B2, fixed by ical/patch.rs (c9d2c245b..74942cd53)
