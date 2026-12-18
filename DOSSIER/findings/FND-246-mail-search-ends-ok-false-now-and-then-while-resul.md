<!-- dossier-format: 1 -->
# FND-246 · Mail search ends ok=false now and then while results still show; the log line ha

- kind: finding
- status: approved
- created: 2026-12-18T23:48:28+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T23:48:28+01:00 by reynan
- valid-from: 2026-12-18T23:48:28+01:00
- task: T-1165
- topic: mail
- history: 2026-12-18T23:48:28+01:00 reynan via reynan-claude: created
- history: 2026-12-18T23:48:28+01:00 reynan via reynan-claude: approved

## Observation

Mail search ends ok=false now and then while results still show; the log line has no cause or account kind. Same start: oauth token_post failed stage=connect cause=received corrupt message of type InvalidContentType.

## Evidence

batch 31 live check on Zephium Custom 1.0.5, 2026-12-18: session log counted 6 search ok=false of 48, earlier session 13 of 27
