<!-- dossier-format: 1 -->
# FND-098 · Fork change: Local mail search (FORK_META v7)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Local mail search (FORK_META v7)

`crates/zephium-store/src/mail_search_v7.sql` (FTS5 contentless_delete index) and `assist_meta_v6.sql` (chat labels, FORK_META v6): the fork track is now v1 to v7

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
