<!-- dossier-format: 1 -->
# FND-393 · Google sign-in does not check the granted scopes, so a calendar token without ca

- kind: finding
- status: approved
- created: 2027-01-01T22:11:12+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-01T22:11:12+01:00 by reynan
- valid-from: 2027-01-01T22:11:12+01:00
- topic: calendar
- history: 2027-01-01T22:11:12+01:00 reynan via reynan-claude: created
- history: 2027-01-01T22:11:12+01:00 reynan via reynan-claude: approved

## Observation

Google sign-in does not check the granted scopes, so a calendar token without calendar permission is stored: Settings shows the calendar as writable, writes get 403 insufficientPermissions, the assistant only hears 'tool not available', and Google calendars stopped syncing

## Evidence

2027-01-01 installed app log: sign_in_again ok, then google op=write status=403 reason=insufficientPermissions five times, also after restart; Google calendars synced_at stayed 2026-12-30 00:04 while Outlook synced; crates/zephium-oauth/src/flow.rs never reads the returned scope. Cause of the missing scope (unticked box) not seen on screen
