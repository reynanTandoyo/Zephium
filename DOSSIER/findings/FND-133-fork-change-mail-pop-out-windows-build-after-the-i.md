<!-- dossier-format: 1 -->
# FND-133 · Fork change: Mail pop-out windows build after the IPC callback (T-754)

- kind: finding
- status: approved
- created: 2026-12-11T10:08:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:08:26+01:00 by reynan
- valid-from: 2026-12-11T10:08:26+01:00
- task: T-754
- topic: upstream-sync
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: approved

## Observation

What the fork changed: desktop/src/mail_window.rs mail_pop_out is async and answers with the build outcome through a oneshot channel. desktop/src/mini.rs (upstream file): open() defers overlay::request through tauri::async_runtime::spawn on Windows so the WebView2 controller is never built inline in an IPC callback. Frame MailPage has a poppingOut guard.

## Evidence

Commits on fix/batch15; current file list from git diff --name-status upstream/main...HEAD.
