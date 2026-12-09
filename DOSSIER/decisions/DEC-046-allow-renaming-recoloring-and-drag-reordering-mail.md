<!-- dossier-format: 1 -->
# DEC-046 · Allow renaming, recoloring, and drag-reordering mail accounts in sidebar

- kind: decision
- status: approved
- created: 2026-12-09T21:37:53+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:37:53+01:00 by reynan
- valid-from: 2026-12-09T21:37:53+01:00
- topic: mail
- code: frame/src/features/mail/components/FolderTree.svelte, frame/src/features/mail/components/AccountEditor.svelte, desktop/src/mail.rs
- history: 2026-12-09T21:37:53+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:37:53+01:00 reynan via reynan-claude: approved

## Decision

Add support for customizing each mail account's sidebar name/label and dot color (via AccountEditor and/or account context menu), and click-drag reordering of accounts in FolderTree persisted across restarts.

## Reason

User Windows QA (2026-12-09, batch12, media_1796848638326_5c2cf3c9.png): requested options to change the account label/name, change the account dot color, and click-drag to reorder accounts in the Mail sidebar.
