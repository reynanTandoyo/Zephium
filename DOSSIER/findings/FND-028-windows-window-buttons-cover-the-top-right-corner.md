<!-- dossier-format: 1 -->
# FND-028 · Windows window buttons cover the top-right corner of Mail and Calendar

- kind: finding
- status: approved
- created: 2026-12-01T21:45:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-01T21:45:16+01:00 by reynan
- valid-from: 2026-12-01T21:45:16+01:00
- task: T-195
- tags: caption,window-buttons,calendar,mail
- topic: modes
- code: desktop/src/platform/windows_caption.rs, frame/src/features/calendar/components/CalendarPage.svelte
- history: 2026-12-01T21:45:16+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:45:16+01:00 reynan via reynan-claude: approved

## Observation

On Windows the native caption (minimize, maximize, close: 138 x 32 logical px) is revealed when the pointer rests on the window top edge (8 px band, 220 ms dwell). Web pages are pushed down by its height, but internal full-window pages (New Tab, Work, Mail, Calendar) only get the buttons in their top-right corner, over whatever sits there. Upstream New Tab steps its button down on the zephium:caption event; the fork Mail and Calendar pages did nothing, so the buttons covered New event and the view switch.

## Evidence

desktop/src/platform/windows_caption.rs (set_page_left, layout, emit_caption), windows_caption_paint.rs, frame NewTab.svelte; user screenshot 2026-12-01
