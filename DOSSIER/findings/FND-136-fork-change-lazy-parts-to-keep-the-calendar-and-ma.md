<!-- dossier-format: 1 -->
# FND-136 · Fork change: lazy parts to keep the Calendar and Mail budgets (batch15)

- kind: finding
- status: approved
- created: 2026-12-11T11:56:23+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T11:56:23+01:00 by reynan
- valid-from: 2026-12-11T11:56:23+01:00
- topic: upstream-sync
- history: 2026-12-11T11:56:23+01:00 reynan via reynan-claude: created
- history: 2026-12-11T11:56:23+01:00 reynan via reynan-claude: approved

## Observation

Upstream files edited so bundle budgets stay as recorded: features/calendar/components/EventEditor.svelte loads RecurrenceFields through LazyView (import warmed in <script module>); features/mail/components/MailPage.svelte loads SearchFilterPanel and FolderPrompt (loadFolderPrompt) with {#await import}; ComposePane.svelte loads Send later's DateField/TimeField (loadWhenFields). Keep these on merge or the budgets fail again.
