<!-- dossier-format: 1 -->
# FND-417 · 1.0.7 live: AI mail jobs take one step, AI clicks do not print, grouped Extensions tab stays

- kind: finding
- status: approved
- created: 2027-01-02T09:59:35+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T09:59:35+01:00 by reynan
- valid-from: 2027-01-02T09:59:35+01:00
- task: T-1626
- topic: ai-apps
- history: 2027-01-02T09:59:35+01:00 reynan via reynan-claude: created
- history: 2027-01-02T09:59:35+01:00 reynan via reynan-claude: approved

## Observation

With an email open, the open-email job calls only mail_open_now, the find job only mail_search and the move job only mail_move: one step each, before up to two. A print button the AI clicks is refused (log: refused no click) and prints on a click by hand right after. An Extensions tab in a tab group is there after a restart.

## Evidence

target/live-qa runs of 2027-01-02, build bf758aa6c
