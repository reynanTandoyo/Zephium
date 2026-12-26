<!-- dossier-format: 1 -->
# FND-309 · Fork change: websites can ask for notifications on Windows

- kind: finding
- status: approved
- created: 2026-12-26T08:14:57+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T08:14:57+01:00 by reynan
- valid-from: 2026-12-26T08:14:57+01:00
- task: T-1240
- topic: upstream-sync
- history: 2026-12-26T08:14:57+01:00 reynan via reynan-claude: created
- history: 2026-12-26T08:14:57+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: crates/zephium-engine/src/host/notification_question.rs (second PermissionRequested listener, holds the deferral). Edits: AllowAlways and DenyAlways in zephium-core permissions/page.rs, settle_page_permission_request for Windows in engine lib.rs, engine_remembers and prompts_enabled in zephium-app shell/page_permissions.rs, PagePermissionKindView::Notifications, the card in PagePermissionPrompt.svelte. It relies on the vendored wry listener being registered first and leaving the state at default.
