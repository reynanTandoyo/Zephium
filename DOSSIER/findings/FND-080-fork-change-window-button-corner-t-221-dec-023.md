<!-- dossier-format: 1 -->
# FND-080 · Fork change: Window-button corner (T-221, DEC-023)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-221
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Window-button corner (T-221, DEC-023)

`frame/src/app/browser/Shell.svelte` (`--caption-height` on Windows), `frame/src/styles/browser.css` (rule `.shell[data-caption] .stage-column > main`: a 24px top inset so every stage page, the New Tab included (DEC-024), starts below the 32px window buttons), tests `CaptionCorner.component.test.ts` (the New Tab tests run first in the file: they need a stage no earlier test navigated) and `CaptionCornerOther.component.test.ts`. A new full-window page needs no code but belongs in the test's view list

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
