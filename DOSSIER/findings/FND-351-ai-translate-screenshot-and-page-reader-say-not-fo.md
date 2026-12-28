<!-- dossier-format: 1 -->
# FND-351 · AI: translate, screenshot and page reader say 'not found' for a page opened in the tab in front

- kind: finding
- status: approved
- created: 2026-12-28T10:44:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T10:44:55+01:00 by reynan
- valid-from: 2026-12-28T10:44:55+01:00
- task: T-1434
- topic: ai-apps
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved

## Observation

AI: translate, screenshot and page reader say 'not found' for a page opened in the tab in front. screenshot::observe_front follows only the sidebar projection (Projection::Items); a page that loads later in the active tab arrives as Projection::Tab and is not seen. The mark for sensitive sites can be out of date the same way.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: translate and screenshot refused on a freshly opened page; worked after switching tabs and back; a sensitive site was refused correctly
