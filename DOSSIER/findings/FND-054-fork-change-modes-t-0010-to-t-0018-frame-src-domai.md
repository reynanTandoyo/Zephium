<!-- dossier-format: 1 -->
# FND-054 · Fork change: Modes (T-0010 to T-0018): frame/src/domain/surface/modes.ts, frame/src/features/sidebar/lib/modes.ts, frame...

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-0010
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Modes (T-0010 to T-0018): `frame/src/domain/surface/modes.ts`, `frame/src/features/sidebar/lib/modes.ts`, `frame/src/features/{mail,calendar}`, `BrowserPage::{Mail,Calendar}` and `BrowserPage::is_mode`

The Browse/Work switch is a data-driven list of modes (Browse, Work, Mail, Calendar) with `mail.enabled` / `calendar.enabled` feature switches. Mail and Calendar pages are lazy placeholders until their features land. Shell code that is shared by every full-window mode checks `is_mode` / `isModePage`; Work-only code (canvas, Work pane, tool redirect) keeps checking Work

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
