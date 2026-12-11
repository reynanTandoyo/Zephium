<!-- dossier-format: 1 -->
# FND-129 · Fork change: Mail search filter (T-746)

- kind: finding
- status: approved
- created: 2026-12-11T10:08:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:08:26+01:00 by reynan
- valid-from: 2026-12-11T10:08:26+01:00
- task: T-746
- topic: upstream-sync
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: fork-only frame/src/domain/mail/search-filter.ts and frame/src/features/mail/components/SearchFilterPanel.svelte. Edits: shared/ui SearchField (trail snippet), domain/mail/mail.svelte.ts (searchFilter, searchAccount, applySearchFilter, clearSearchFilter), MailPage and MessageList, crates/zephium-mail search_query.rs (body: operator) and imap.rs (BODY), desktop/src/mail.rs search_filter (body words count as text). 17 mail_search_filter* message keys.

## Evidence

Commits on fix/batch15; current file list from git diff --name-status upstream/main...HEAD.
