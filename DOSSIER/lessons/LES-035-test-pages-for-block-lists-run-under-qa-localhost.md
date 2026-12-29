<!-- dossier-format: 1 -->
# LES-035 · Test pages for block lists run under qa.localhost, never plain localhost, and cl

- kind: lesson
- status: approved
- created: 2026-12-29T16:52:25+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- task: T-1573
- topic: testing
- approved: 2026-12-29T20:18:34+01:00 by reynan
- valid-from: 2026-12-29T20:18:34+01:00
- history: 2026-12-29T16:52:25+01:00 reynan via reynan-claude: created
- history: 2026-12-29T20:18:34+01:00 reynan via reynan-claude: approved

## Statement

Test pages for block lists run under qa.localhost, never plain localhost, and closing test tabs goes by their address, not by comparing lists of tabs

## Valid for

Live checks of Zephium on this computer

## Evidence

2026-12-29: consent.mjs passed on localhost while Refuse only hid banners elsewhere; one script closed a tab of the person
