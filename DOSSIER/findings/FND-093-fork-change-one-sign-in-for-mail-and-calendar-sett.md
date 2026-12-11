<!-- dossier-format: 1 -->
# FND-093 · Fork change: One sign-in for Mail and Calendar, Settings > Accounts (T-234)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-234
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: One sign-in for Mail and Calendar, Settings > Accounts (T-234)

`desktop/src/oauth.rs` (`take_grant_for(handle, Purpose)`: a grant works once per purpose asked for; the copy for a later purpose carries an expired token so Microsoft refreshes with Graph scopes), `mail.rs` and `calendar.rs` take the grant for their own purpose. Frame: `domain/account-setup/` (`AccountSetup` moved from `domain/mail`), `domain/accounts/` (`mergeAccounts`, `AccountDirectory`), `features/accounts/` (`AddAccountForm`, `AccountsList`), `shared/lib/{native-call,email}.ts`, `settings/.../AccountsPage.svelte` (Features group, shown while Mail or Calendar is on), `accounts_*` keys, calendar `addOauthAccount` removed. Upstream-file edits: `settings-model.ts`, `settings-state.svelte.ts`, `Settings.svelte`, `architecture.config.js`, `bundle-budgets.json`, `profiles_*` messages

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
