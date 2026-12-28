<!-- dossier-format: 1 -->
# FND-343 · The article extraction behind reader view (page_article) has no sensitive-site c

- kind: finding
- status: approved
- created: 2026-12-28T04:44:31+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T04:44:31+01:00 by reynan
- valid-from: 2026-12-28T04:44:31+01:00
- task: T-1422
- topic: ai-apps
- history: 2026-12-28T04:44:31+01:00 reynan via reynan-claude: created
- history: 2026-12-28T04:44:31+01:00 reynan via reynan-claude: approved

## Observation

The article extraction behind reader view (page_article) has no sensitive-site check of its own; only page_read has one. Every AI tool that uses crate::reader::extract must check work_sites::is_sensitive first (found in the review of T-1381, fixed by T-1422 before any build).
