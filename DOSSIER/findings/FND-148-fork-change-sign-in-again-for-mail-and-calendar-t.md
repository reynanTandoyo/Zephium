<!-- dossier-format: 1 -->
# FND-148 · Fork change: sign in again for Mail and Calendar (T-779, DEC-081)

- kind: finding
- status: approved
- created: 2026-12-12T14:25:07+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T14:25:07+01:00 by reynan
- valid-from: 2026-12-12T14:25:07+01:00
- task: T-779
- topic: upstream-sync
- history: 2026-12-12T14:25:07+01:00 reynan via reynan-claude: created
- history: 2026-12-12T14:25:07+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: frame SignInAgain.svelte, domain/accounts/sign-in-again.svelte.ts, domain/calendar/password-request.svelte.ts and tests. New commands oauth_sign_in_again, calendar_sign_in_again, calendar_sign_in_failed, calendar_update_caldav_password registered in upstream desktop/src/lib.rs. Upstream edit frame/src/app/browser/Shell.svelte (openMailSettings). Fork files edited: desktop mail.rs, calendar.rs, oauth.rs, oauth_builtin.rs; zephium-calendar service.rs and service/oauth.rs; Mail and Calendar frame components.

## Evidence

Commits 39f4e003a and dfb6a02be on fix/batch17 (2026-12-12).
