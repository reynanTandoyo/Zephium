<!-- dossier-format: 1 -->
# DEC-053 · Redesign utility side-panel headers: direct Full mode and Close buttons on all tools

- kind: decision
- status: approved
- created: 2026-12-09T21:46:09+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:46:09+01:00 by reynan
- valid-from: 2026-12-09T21:46:09+01:00
- topic: modes
- supersedes: DEC-052
- code: frame/src/app/browser/Shell.svelte, frame/src/features/downloads, frame/src/features/notes, frame/src/features/tasks, frame/src/features/history, frame/src/features/time
- history: 2026-12-09T21:46:09+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:46:09+01:00 reynan via reynan-claude: approved

## Decision

Redesign the utility side-panel header across all tools (Downloads, Notes, Tasks, History, Time, etc.) so 'Full mode' (expand) and 'Close' (X) are direct icon buttons in the header bar, 'Full mode' works for every tool including Downloads, and '...' is only shown when a tool has additional actions (such as Recently Deleted, Show Notes Folder, Trash, or Time settings).

## Reason

User Windows QA (2026-12-09, batch12, media_1796849043342_9370856c.png, e686e5f1.png, ff1c679d.png, 6a630d4d.jpg, 854ad313.jpg): burying 'Full mode' and 'Close tool' inside '...' on Notes/Tasks/History/Time (and omitting 'Full mode' on Downloads) is bad UX.
