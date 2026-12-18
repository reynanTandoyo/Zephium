<!-- dossier-format: 1 -->
# FND-228 · Batch 28 live: a file address typed into the address bar now downloads (T-1136 w

- kind: finding
- status: approved
- created: 2026-12-18T09:58:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T09:58:27+01:00 by reynan
- valid-from: 2026-12-18T09:58:27+01:00
- task: T-1146
- tags: live-test,booster
- topic: modes
- history: 2026-12-18T09:58:27+01:00 reynan via reynan-claude: created
- history: 2026-12-18T09:58:27+01:00 reynan via reynan-claude: approved

## Observation

Batch 28 live: a file address typed into the address bar now downloads (T-1136 works) but is never boosted: the range probe declines with 'network' after the headers arrive, while the same file from a page link is boosted with 8 parts

## Evidence

diagnostics session -16308: 'boost headers ready', 'boost declined (network)'; link: 'boost took over (parts=8)'
