<!-- dossier-format: 1 -->
# FND-090 · Fork change: Built-in OAuth clients (T-233, DEC-025)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-233
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Built-in OAuth clients (T-233, DEC-025)

`desktop/src/oauth_builtin.rs` (the Google and Microsoft client IDs as constants; `built_in`/`resolve`: a blank client ID uses the built-in client, a typed ID wins with the person's own secret; command `oauth_builtin_providers` returns provider names only, never an ID or secret), `desktop/oauth_builtin_config.rs` (build-time source, shared with `desktop/build.rs`: the Google client secret from the git-ignored `desktop/oauth-builtin.local.json` or the environment variable `ZEPHIUM_GOOGLE_CLIENT_SECRET`, compiled in with `cargo:rustc-env`, never printed; a build without it has no built-in Google client; Microsoft is a public client with no secret and is always built in), `.gitignore` entry for the local file, `frame/src/shared/ipc/oauth-builtin.ts`, `AccountSetup` (`builtIn`, `usesBuiltIn`, `setOwnClient`) in `frame/src/domain/mail/setup.svelte.ts`, `AccountSetupForm.svelte` and Calendar `AccountsPanel.svelte` ("Use my own client ID" disclosure hides client ID, secret and tenant), `mail_oauth_*`/`calendar_oauth_*` built-in strings in `frame/messages/*.json`, tests `MailOAuthBuiltIn` and `CalendarBuiltInSignIn`, `docs/fork-oauth.md` section A0. Upstream-file edits: `mod oauth_builtin;` and the command list in `desktop/src/lib.rs`, `oauth_sign_in` in `desktop/src/oauth.rs`, one call in `desktop/build.rs`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
