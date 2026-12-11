<!-- dossier-format: 1 -->
# FND-094 · Fork change: OAuth hardening, Zephium-tab fallback, diagnostics log, Android-style Accounts, Settings Notifications/Perm...

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-238
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: OAuth hardening, Zephium-tab fallback, diagnostics log, Android-style Accounts, Settings Notifications/Permissions, Mail/Calendar account links, rail fix (T-238 to T-241, T-243 to T-249)

`desktop/src/diagnostics_log.rs` (size-rotated sanitized profile diagnostics log mirroring `write_diagnostic`), `frame/src/features/settings/components/sections/PermissionsPage.svelte` and `PermissionsPage.component.test.ts` (Features group under Notifications, 12 `permissions.default.*` preferences in `crates/zephium-core/src/preferences.rs` and `frame/src/domain/preferences/preferences.svelte.ts`), `crates/zephium-oauth/src/{error,flow,loopback}.rs` (`BrowserUnavailable`, concurrent IPv4/IPv6 loopback, cancel during token exchange), `desktop/src/oauth.rs` (STA COM `ShellExecuteW`, RAII `WaitingGuard`, immediate cancel slot release, `ConsentOpener` falling back to Zephium tab when Zephium is default browser, failure category logging), `desktop/src/default_browser.rs` (`is_default_blocking`), `frame/src/features/accounts/components/AccountsList.svelte` (Android-style list + detail view), `frame/src/features/{mail,calendar}/components/{MailPage,CalendarPage}.svelte` (active account + Settings > Accounts link), `frame/src/app/browser/Shell.svelte` (`paneled` excludes `inMode`, `openAccountsSettings`), `desktop/src/lib.rs` (`mod diagnostics_log;`, `write_diagnostic` mirror, `svelte_chrome_keeps_the_synchronous_presentation_contract` `out:` directive check)

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
