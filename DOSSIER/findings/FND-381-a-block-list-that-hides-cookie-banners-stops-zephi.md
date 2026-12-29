<!-- dossier-format: 1 -->
# FND-381 · A block list that hides cookie banners stops Zephium from refusing them

- kind: finding
- status: approved
- created: 2026-12-29T10:09:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T10:09:47+01:00 by reynan
- valid-from: 2026-12-29T10:09:47+01:00
- task: T-1485
- topic: modes
- history: 2026-12-29T10:09:47+01:00 reynan via reynan-claude: created
- history: 2026-12-29T10:09:47+01:00 reynan via reynan-claude: approved

## Observation

Probe of 2026-12-29: with AdGuard's hiding rules on the page, the rule set found no banner on bbc.com, spiegel.de and dhl.de and could not finish on otto.de; without them it refused or hid all four. So the cookie list is on only for the choice Only hide; Refuse and Off keep it off.
