<!-- dossier-format: 1 -->
# FND-222 · Small downloads are logged as 'boost declined (scheme)' because candidate() retu

- kind: finding
- status: approved
- created: 2026-12-17T13:34:28+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T13:34:28+01:00 by reynan
- valid-from: 2026-12-17T13:34:28+01:00
- task: T-1138
- topic: modes
- history: 2026-12-17T13:34:28+01:00 reynan via reynan-claude: created
- history: 2026-12-17T13:34:28+01:00 reynan via reynan-claude: approved

## Observation

Small downloads are logged as 'boost declined (scheme)' because candidate() returns None for both reasons

## Evidence

Live check 2026-12-17: GitHub ripgrep Download ZIP 754 KB; boost_policy.rs admit() maps None to Scheme
