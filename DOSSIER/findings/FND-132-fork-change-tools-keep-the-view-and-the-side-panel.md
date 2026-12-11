<!-- dossier-format: 1 -->
# FND-132 · Fork change: Tools keep the view and the Side panel button (T-741, T-742)

- kind: finding
- status: approved
- created: 2026-12-11T10:08:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:08:26+01:00 by reynan
- valid-from: 2026-12-11T10:08:26+01:00
- task: T-742
- topic: upstream-sync
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: fork-only frame/src/session/ToolDockButton.svelte. Edits: frame/src/session/tools.svelte.ts (side sheet over Mail/Calendar/Work, place(), dock()), Sidebar.svelte and AskSheet.svelte widths, Library/History/Time/Notes pages and TasksNavigation get the button. Message keys tool_dock_panel and tool_open_full.

## Evidence

Commits on fix/batch15; current file list from git diff --name-status upstream/main...HEAD.
