<!-- dossier-format: 1 -->
# Map of ZEPH

## desktop

- purpose: Tauri host: composes native hosts and privileged IPC commands; fork IPC lives in mail.rs, calendar.rs, oauth.rs, ai_apps.rs, legacy_vault.rs
- start: src/lib.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## crates/zephium-core

- purpose: Domain types, reducers and ports (upstream); fork edits only work/model.rs providers and preferences.rs allow-lists
- start: src/lib.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## crates/zephium-app

- purpose: Application state coordinator (upstream); fork adds work_models_cli.rs and Gemini in shell/kept_sites.rs
- start: src/lib.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## crates/zephium-engine

- purpose: Browser views and platform adapters (upstream, untouched by the fork)
- start: src/lib.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## crates/zephium-store

- purpose: Durable records (SQLite); fork adds mail_cache.rs and calendar_cache.rs, today in META v29-v32 of the upstream migrations.rs
- start: src/migrations.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## crates/zephium-mail

- purpose: Fork mail engine: IMAP (async-imap), MIME, SMTP (lettre), rules, mailto, bounded server reads; passwords only in the OS vault
- start: src/lib.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## crates/zephium-calendar

- purpose: Fork calendar engine: iCalendar parse/patch, RRULE, CalDAV, ICS feeds, Google and Microsoft providers, reminders, iTIP invitations
- start: src/service.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## crates/zephium-oauth

- purpose: Fork OAuth: PKCE loopback sign-in for Microsoft and Google, refresh tokens in the OS vault with chunked generations
- start: src/lib.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## crates/zephium-cli-models

- purpose: Fork: AI command-line apps (Claude Code, Antigravity, OpenCode) as WorkModelClient backends
- start: src/lib.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## crates/zephium-private-fs

- purpose: Private filesystem checks; Windows storage admits only listed app identities (NativeApplication::Custom is the fork's)
- start: src/platform/windows/native_storage.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set
- history: 2026-11-26T23:33:17+01:00 reynan via reynan-claude: changed — field start

## crates/zephium-credentials

- purpose: OS vault access (Windows Credential Manager); upstream now namespaces targets per build identity
- start: src/windows.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## frame

- purpose: Svelte interface: app composition, features, domain projections, session, shared primitives (docs/frontend.md)
- start: src/app
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## frame/src/features/mail

- purpose: Fork Mail UI: lazy MailPage, folders, list, sandboxed reading pane, compose, settings, invitation card
- start: components/MailPage.svelte
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## frame/src/features/calendar

- purpose: Fork Calendar UI: day, week, month, agenda, editor, accounts
- start: components/CalendarPage.svelte
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set
- history: 2026-11-26T23:33:17+01:00 reynan via reynan-claude: changed — field start

## frame/src/domain/mail

- purpose: Fork Mail store over mail_* IPC, threading, HTML sanitiser, compose, unread badge
- start: index.ts
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## frame/src/domain/calendar

- purpose: Fork Calendar store over calendar_* IPC, date and layout math, drafts, meeting links
- start: index.ts
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## frame/src/domain/mail-invitation

- purpose: Fork invitation card logic: display-only sender check, answer then send iMIP REPLY
- start: index.ts
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## xtask

- purpose: Development and qualification tools (upstream)
- start: src/main.rs
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

## vendor

- purpose: Reviewed forks of third-party code with FORK.toml provenance (upstream)
- history: 2026-11-26T23:33:08+01:00 reynan via reynan-claude: set

