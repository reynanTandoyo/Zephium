<!-- dossier-format: 1 -->
# FND-292 · Fork change: Settings in 19 pages, side list loads on demand

- kind: finding
- status: approved
- created: 2026-12-26T03:18:01+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T03:18:01+01:00 by reynan
- valid-from: 2026-12-26T03:18:01+01:00
- task: T-1207
- topic: upstream-sync
- history: 2026-12-26T03:18:01+01:00 reynan via reynan-claude: created
- history: 2026-12-26T03:18:01+01:00 reynan via reynan-claude: approved

## Observation

Settings parts keep the upstream ids (lib/settings-model.ts), pages group them; new fork files sections/AskPage, WebsitesPage, PasswordsPage, lib/search-words.ts, lib/everyday-words.svelte.ts. Shell.svelte loads SettingsNavigation on demand to keep the startup size. A new upstream settings page must be given a page in settings-model.ts.
