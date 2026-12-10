<!-- dossier-format: 1 -->
# DEC-065 · Readable floating surfaces are opaque; translucency only for decorative backdrops

- kind: decision
- status: approved
- created: 2026-12-10T08:40:38+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-10T08:40:38+01:00 by reynan
- valid-from: 2026-12-10T08:40:38+01:00
- task: T-694
- topic: modes
- code: frame/src/shared/ui/Menu/surface.css, frame/src/shared/ui/Menu/material.ts
- history: 2026-12-10T08:40:38+01:00 reynan via reynan-claude: created
- history: 2026-12-10T08:40:38+01:00 reynan via reynan-claude: approved

## Decision

Surfaces that carry text or controls you read or click are opaque: menus, context menus, dropdowns, popovers, tooltips, dialogs and panels over Mail, Calendar, pages and lists use the solid float colour with no blur. Translucency and blur stay only for surfaces with nothing to read behind or on them (window backdrop material, sidebar glass, scrims). Each floating surface's material is checked by a component test that reads its computed background, so a translucent menu over content fails the test.

## Reason

reynan (2026-12-10): translucent menus over mail text are unreadable clutter; asked for a clear split between opaque and translucent and left the per-element choice to the agent with a test. Upstream surface.css already notes WebView2 cannot blur reliably and has an opaque menu variant.

## Rejected

Opaque only in Mail: other modes show the same bleed-through. Keep upstream all-translucent menus: unreadable on Windows WebView2.
