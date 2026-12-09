<!-- dossier-format: 1 -->
# DEC-044 · Remove extension pin button and tie sidebar visibility to active toggle

- kind: decision
- status: approved
- created: 2026-12-09T20:35:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T20:35:26+01:00 by reynan
- valid-from: 2026-12-09T20:35:26+01:00
- topic: modes
- code: frame/src/features/settings/components/PasswordManagerCard.svelte, frame/src/features/settings/components/PasswordManagerGroup.svelte, frame/src/features/extensions/components/PinnedExtensions.svelte
- history: 2026-12-09T20:35:26+01:00 reynan via reynan-claude: created
- history: 2026-12-09T20:35:26+01:00 reynan via reynan-claude: approved

## Decision

Remove the separate pin button from extension cards in Settings, and show all active/enabled extensions in the left sidebar panel automatically (hiding them when deactivated).

## Reason

User Windows QA (2026-12-09, batch11, media_1796844864103_0b2a65bd.png): having both an active toggle and a separate pin icon on extension cards caused NordVPN to be hidden from the left sidebar; user requested removing the pin button so active extensions are shown in the left panel and deactivated extensions are hidden.
