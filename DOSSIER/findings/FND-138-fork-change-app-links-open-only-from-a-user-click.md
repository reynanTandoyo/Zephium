<!-- dossier-format: 1 -->
# FND-138 · Fork change: App links open only from a user click (T-768)

- kind: finding
- status: approved
- created: 2026-12-12T02:09:00+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T02:09:00+01:00 by reynan
- valid-from: 2026-12-12T02:09:00+01:00
- task: T-768
- topic: upstream-sync
- history: 2026-12-12T02:09:00+01:00 reynan via reynan-claude: created
- history: 2026-12-12T02:09:00+01:00 reynan via reynan-claude: approved

## Observation

Fork-only crates/zephium-engine/src/platform/windows/app_links.rs reads the main-frame NavigationStarting IsUserInitiated flag. Edits to upstream: crates/zephium-engine/src/host/construction.rs (gesture-less report removed), platform/windows/mod.rs (module), platform/windows/apps.rs (OpenWith.exe and 'Pick an app' count as no app).

## Evidence

Commits on fix/batch16 (2026-12-11/12); current file list from git diff --name-status upstream/main...HEAD.
