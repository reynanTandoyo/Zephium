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
- history: 2026-12-12T22:33:46+01:00 reynan via reynan-claude: changed — section Observation, section Evidence
- history: 2026-12-13T00:07:03+01:00 reynan via reynan-claude: changed — section Observation, section Evidence

## Observation

Fork-only: frame SignInAgain.svelte, domain/accounts/sign-in-again.svelte.ts, domain/account-password/ (index.ts, mail.svelte.ts, calendar.svelte.ts: the mail and CalDAV password requests, re-exported by domain/mail and domain/calendar so Settings > Accounts needs neither domain) and tests. New commands oauth_sign_in_again, calendar_sign_in_again, calendar_sign_in_failed, calendar_update_caldav_password registered in upstream desktop/src/lib.rs. Upstream edit frame/src/app/browser/Shell.svelte (openMailSettings). Fork files edited: desktop mail.rs, calendar.rs, oauth.rs, oauth_builtin.rs; zephium-calendar service.rs and service/oauth.rs; Mail and Calendar frame components. Batch17 UI (T-789, T-790, T-791, DEC-085, DEC-086): SignInAgain.svelte redesigned and also used in Settings > Accounts (AccountsList, AccountsPage); Settings > Mail one collapsible section per account (MailSettingsPage). Upstream edit: frame/src/shared/ui/TextArea/TextArea.svelte gains labelHidden (as Field has). Message keys accounts_sign_in_failed/current/title, mail_settings_identity, mail_settings_drag added; mail_sign_in_failed, mail_settings_move_up_for/down_for, mail_settings_sign_in removed. Upstream edit to frame/bundle-budgets.json: one new entry for lazy AssistPage (T-796).

## Evidence

Commits 39f4e003a and dfb6a02be on fix/batch17; T-789/790/791 commits 768fa4e35, 11f0385b6, 97910023b, merge 72966535f (2026-12-12); password requests moved to domain/account-password in e0ded75e8, AssistPage budget e76608ae6 (2026-12-13).
