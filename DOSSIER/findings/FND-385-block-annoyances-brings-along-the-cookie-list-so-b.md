<!-- dossier-format: 1 -->
# FND-385 · Block annoyances brings along the cookie list, so banners are hidden instead of refused

- kind: finding
- status: approved
- created: 2026-12-29T16:41:15+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T16:41:15+01:00 by reynan
- valid-from: 2026-12-29T16:41:15+01:00
- task: T-1567
- topic: modes
- history: 2026-12-29T16:41:15+01:00 reynan via reynan-claude: created
- history: 2026-12-29T16:41:15+01:00 reynan via reynan-claude: approved

## Observation

Live check 2026-12-29, installed app: 25,450 of the 28,311 rules of the cookie list are also in Fanboy's Annoyance List. With that list on (reynan's setting) and Refuse, the test banner on qa.localhost was only hidden; with it off its Reject button was pressed. Extends FND-381. Plain localhost does not show it: the lists switch general hiding off there.
