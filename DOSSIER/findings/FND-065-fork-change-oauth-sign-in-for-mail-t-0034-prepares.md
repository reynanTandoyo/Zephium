<!-- dossier-format: 1 -->
# FND-065 · Fork change: OAuth sign-in for mail (T-0034, prepares T-0040; design and setup guide docs/fork-oauth.md)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-0034
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: OAuth sign-in for mail (T-0034, prepares T-0040; design and setup guide `docs/fork-oauth.md`)

new crate `crates/zephium-oauth` (PKCE, loopback redirect, token exchange/refresh, Microsoft + Google; user-supplied client ID, none committed; refresh tokens only in the OS vault as `app.zephium.oauth\|<account id>`; a record over 2 KiB is split over `...\|<account id>\|<generation>\|0..n` entries behind a `ZCH2` header in the account entry (Windows allows 2,560 bytes per entry); a new record goes to the other generation and the header switches to it, so a failed write leaves the old record whole; written, read and removed in one vault turn, short records keep the old single-entry JSON, `ZCH1` records still read; the loopback listener answers 400 to a wrong `state` and keeps waiting, counted against its connection limit and timeout), new `desktop/src/oauth.rs` (`oauth_*` commands, system-browser opener); `crates/zephium-mail` gains `auth.rs` (`AuthKind`, XOAUTH2) and an `auth` field on `Account` (serde default = password); small edits in `desktop/src/mail.rs` (`oauth_grant`, `oauth` on the account DTO, app setting `mail.auth`), `desktop/src/lib.rs` (`mod oauth;`, command list), `desktop/Cargo.toml`, root `Cargo.toml`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
