<!-- dossier-format: 1 -->
# FND-063 · Fork change: Mail cache (T-0025)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-0025
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Mail cache (T-0025)

`crates/zephium-store/src/mail_cache.rs`, `mail_schema_v1.sql` (`FORK_META` v1), `hub/mail.rs`, `actor/mail.rs`. Tables sit in the app-wide `fork.sqlite` database (`FORK_META` v1–v4, not `META` v29–v32), never hold a password `MailCache::contacts` (T-0036: address suggestions from cached sent and received mail, ranked by frequency and recency, bounded scan, no migration) `FORK_META` v5 `mail_seal_v5.sql` (plain body columns dropped, `body_sealed` BLOB, snippets blanked and never stored; pinned fingerprint, a v4 upgrade test and a file-level no-plaintext test); `store_sealed_body`, `cached_sealed_body`, `clear_messages`.

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
