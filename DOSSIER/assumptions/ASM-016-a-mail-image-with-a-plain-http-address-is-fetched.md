<!-- dossier-format: 1 -->
# ASM-016 · A mail image with a plain http:// address is fetched at its https:// form (as Ch

- kind: assumption
- status: approved
- created: 2026-12-15T23:15:30+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T23:15:30+01:00 by reynan
- valid-from: 2026-12-15T23:15:30+01:00
- state: open
- task: T-981
- topic: mail
- settle-by: T-1030 live check: the Outlet46 newsletter shows Load images and its pictures
- history: 2026-12-15T23:15:30+01:00 reynan via reynan-claude: created
- history: 2026-12-15T23:15:30+01:00 reynan via reynan-claude: approved

## Assumption

A mail image with a plain http:// address is fetched at its https:// form (as Chrome upgrades mixed images), never over plain http; the message-references check, https-only fetching and all limits stay; with the 'Always' setting such images now load automatically.

## Reason

T-981 planning: reynan could not load a newsletter's http images; the fix direction was chosen by the planner, not by reynan
