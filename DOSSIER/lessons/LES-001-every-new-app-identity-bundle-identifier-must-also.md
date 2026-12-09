<!-- dossier-format: 1 -->
# LES-001 · Every new app identity (bundle identifier) must also be added to the Windows sto

- kind: lesson
- status: approved
- created: 2026-11-26T23:35:27+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: build-release,vault
- code: crates/zephium-private-fs/src/platform/windows/native_storage.rs
- tags: identity,windows-storage,startup
- related: FND-001
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-001
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Statement

Every new app identity (bundle identifier) must also be added to the Windows storage allow-list (NativeApplication in zephium-private-fs and its mapping in zephium-store windows_work_storage.rs), or the app refuses to start.

## Valid for

Windows builds with a bundle identifier other than app.zephium and app.zephium.dev

## Evidence

T-0009 (2026-11-13): release launch failed, then started after adding NativeApplication::Custom
