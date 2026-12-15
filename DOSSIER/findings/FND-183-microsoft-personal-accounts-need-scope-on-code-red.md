<!-- dossier-format: 1 -->
# FND-183 · Microsoft personal accounts need scope on code redemption

- kind: finding
- status: approved
- created: 2026-12-14T20:34:08+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-14T20:34:08+01:00 by reynan
- valid-from: 2026-12-14T20:34:08+01:00
- topic: oauth
- history: 2026-12-14T20:34:08+01:00 reynan via reynan-claude: created
- history: 2026-12-14T20:34:08+01:00 reynan via reynan-claude: approved

## Observation

Sign in with Microsoft failed for a personal outlook.com account with 'rejected': the token endpoint answered 400 invalid_scope AADSTS70011 because the code redemption carried no scope. Work accounts tolerate that; personal ones do not. Fixed in 086ce40f4 (exchange names the first purpose's scopes + openid email). Standalone probe: with scope the exchange returns a refresh token and an id_token, and a refresh for Graph Calendars.ReadWrite works.

## Evidence

probe 2026-12-14 19:31Z and 19:3xZ against login.microsoftonline.com/common; commit 086ce40f4
