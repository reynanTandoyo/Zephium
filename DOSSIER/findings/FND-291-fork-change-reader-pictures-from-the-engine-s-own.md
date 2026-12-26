<!-- dossier-format: 1 -->
# FND-291 · Fork change: Reader pictures from the engine's own copy

- kind: finding
- status: approved
- created: 2026-12-26T03:18:01+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T03:18:01+01:00 by reynan
- valid-from: 2026-12-26T03:18:01+01:00
- task: T-1231
- topic: upstream-sync
- history: 2026-12-26T03:18:01+01:00 reynan via reynan-claude: created
- history: 2026-12-26T03:18:01+01:00 reynan via reynan-claude: approved

## Observation

Fork-only files: crates/zephium-engine/src/page_pictures.rs, host/page_pictures.rs, platform/windows/page_pictures.rs. Small edits in lib.rs, host/mod.rs, platform/windows/mod.rs, automatic_pip.rs (call is pub(super)) and desktop/src/reader.rs. The bytes come from Page.getResourceContent (Page.enable, then Page.disable), no request to a website; Rust decodes and writes them anew. Page.disable is safe while no other normal tab code uses the Page domain; check that after an upstream merge.
