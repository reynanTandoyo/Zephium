<!-- dossier-format: 1 -->
# FND-079 · Fork change: Window buttons, Alt+D and IME Escape (T-194 to T-196, T-204, T-205)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-194
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Window buttons, Alt+D and IME Escape (T-194 to T-196, T-204, T-205)

`frame/src/shared/lib/caption.ts` (`CAPTION_CONTROLS_WIDTH` 138, `captionReserve`; the per-page Mail and Calendar reserves of T-195 and T-196 were replaced by the shared rule in the next row); Escape handlers in `ComposePane.svelte`, `AddressField.svelte` (mail) and `CalendarPage.svelte` ignore a key during composition; `Shell.svelte` handles `url.focus` while a mode page is in front by returning to Browse (DEC-019)

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
