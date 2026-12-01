<!-- dossier-format: 1 -->
# DEC-011 · Modes are a data-driven list with per-mode feature switches

- kind: decision
- status: approved
- created: 2026-11-26T23:34:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:14+01:00 by reynan
- valid-from: 2026-11-26T23:34:14+01:00
- task: T-0010
- topic: modes
- code: frame/src/domain/surface/modes.ts, frame/src/features/sidebar/lib/modes.ts
- tags: modes,sidebar,feature-switch
- related: DEC-017
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-017

## Decision

Browse, Work, Mail and Calendar are a data-driven list of modes, each with a feature switch (mail.enabled, calendar.enabled). Shared full-window behaviour checks is_mode / isModePage; Work-only code (canvas, Work pane, tool redirect) keeps checking Work.

## Reason

Adds Mail and Calendar as full-window modes without duplicating the Work special cases.
