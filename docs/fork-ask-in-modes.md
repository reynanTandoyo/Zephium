# Ask Zephium in every mode

Owner: fork `reynanTandoyo/Zephium` (T-298, T-430). Read
[fork-ui-rules.md](fork-ui-rules.md) first: the stage frame stays constant
(DEC-022) and Alt+D / Ctrl+L still return to Browse (DEC-019).

## The bug

`frame/src/session/tools.svelte.ts` `open(kind)` queues the tool and calls
`browser.open(null)` whenever the page is not Browse or Work. Mail and
Calendar are mode pages, so the person is thrown back to Browse and the panel
then opens in the left tool column. In Work the tool opens and the sidebar
effect (`Sidebar.svelte`, the `$effect` that closes any tool on entering a
mode) closes it again. Mode pages have no tool column of their own.

## Decision

The Ask panel is the same assist panel (`loadAssistPanel` with `ToolFrame`) in
every place. Only where it is drawn differs:

| Page                                                       | Where the panel is drawn                                                          | What changes                                                                   |
| ---------------------------------------------------------- | --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| Browse tab, New Tab, PDF viewer tab                        | The existing tool column beside the rail (372 px)                                 | Nothing. New Tab and the PDF viewer are Browse tabs (`currentPage() === null`) |
| Mail, Calendar, Work                                       | A left sheet laid over the page, inside `.stage-column`, 372 px wide, full height | New: `tools.overPage()` and `AskSheet.svelte`                                  |
| Settings                                                   | The same left sheet over the settings page                                        | New. The settings navigation column stays as it is                             |
| Other internal pages (extensions, downloads, library, ...) | Unchanged: queue, return to Browse, open in the column                            | Out of scope                                                                   |

Rules for the sheet:

- It never pushes or resizes the page beneath it (the stage page, the Mail
  list column, the Calendar grid). It is absolutely positioned at the inline
  start of `.stage-column` with the surface and shadow tokens of the tool
  column, and it fades in (no movement, reduced motion respected).
- `setPanelExtent` is not called for it: the native page is not moved aside.
- The rail column keeps its compact shape (`tool` stays `null` in the
  sidebar while the panel is over a page).
- It closes with the `tool.ai` command (second press), the Close row and
  Escape (when nothing inside takes Escape first, the same rule as
  `Sidebar.escape`).
- Switching from a mode to another mode, or from Browse into a mode, keeps the
  panel open; entering a mode from Browse turns the column panel into the
  sheet, leaving a mode for Browse turns the sheet back into the column panel.
  Other tools (notes, tasks, history, ...) keep today's behaviour.

## Focus

On open focus moves into the composer. On close it returns to the element that
opened it (the profile menu row, the toolbar button) or, when that is gone, to
the page's main region. Alt+D / Ctrl+L in Mail, Calendar and Work (DEC-019)
returns to Browse and focuses the address field; the panel is not closed by
it and becomes the column panel again.

## Context from Mail and Calendar

The open message, thread or event is handed to the panel only after the person
asks, through Rust-built bounded text, never as page text (see
[fork-mail-ai.md](fork-mail-ai.md), T-297).

## Tests

- `tools.svelte.test.ts`: `ai` from Mail, Calendar, Work and Settings does not
  call `surface.open`, `overPage` is true, a second press closes, Browse is
  unchanged, `notes` from Mail still queues Browse.
- `AskOverPage.component.test.ts`: Ask survives a switch into a mode, the rail
  rect does not change, Notes still closes.
- `AskSheet.component.test.ts`: sheet rect (start of the stage, 372 wide,
  inside the stage), page rects identical before and after, focus returns.
- `AskEveryMode.component.test.ts`: all six pages, Alt+D, de and ru, dark and
  light, keyboard only.
