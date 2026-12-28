<!-- dossier-format: 1 -->
# FND-368 · Fork change: mail.rs recount() counts the folders of a move or delete again and

- kind: finding
- status: approved
- created: 2026-12-28T22:40:22+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T22:40:22+01:00 by reynan
- valid-from: 2026-12-28T22:40:22+01:00
- task: T-1454
- topic: upstream-sync
- history: 2026-12-28T22:40:22+01:00 reynan via reynan-claude: created
- history: 2026-12-28T22:40:22+01:00 reynan via reynan-claude: approved

## Observation

Fork change: mail.rs recount() counts the folders of a move or delete again and saves only unread and total, never UIDNEXT, so classify() still sees new mail; ask_folders_counted() overlays live counts for the AI folder list without saving them

## Evidence

87b7ff206
