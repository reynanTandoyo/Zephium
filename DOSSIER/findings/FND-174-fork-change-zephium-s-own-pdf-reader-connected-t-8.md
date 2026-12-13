<!-- dossier-format: 1 -->
# FND-174 · Fork change: Zephium's own PDF reader connected (T-812, T-814, T-815)

- kind: finding
- status: approved
- created: 2026-12-13T19:19:59+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T19:19:59+01:00 by reynan
- valid-from: 2026-12-13T19:19:59+01:00
- task: T-812
- topic: upstream-sync
- history: 2026-12-13T19:19:59+01:00 reynan via reynan-claude: created
- history: 2026-12-13T19:19:59+01:00 reynan via reynan-claude: approved

## Observation

What the fork changed: Windows engine (crates/zephium-engine/src/platform/windows/pdf_documents.rs, fork-owned) reads top-level application/pdf responses (200/203, <=128 MiB, %PDF- signature) with GetContent and sends EngineEvent::PdfDocument; zephium-app shell/pdf_documents.rs keeps a memory-only store (16 documents, 512 MiB) and covers the tab with a runtime-only PDF cover that keeps the page's history; desktop/src/pdf.rs (fork) exposes Main-only pdf_* commands (open file dialog, read chunk, save/save as to the chosen path, close, extract text); frame/src/features/pdf has the reader (pdf.js worker, no scripting/XFA/eval; find, outline, thumbnails, rotate, zoom, print via the native print path). Upstream files edited: zephium-core item.rs, items.rs, session.rs, lib.rs, ports/engine.rs, commands.rs; zephium-ipc lib.rs; zephium-app api.rs, lib.rs, shell mod.rs, tabs.rs, profile_deletion.rs, engine_events.rs, projections.rs, browser_pages.rs, view_lifecycle.rs, operations.rs, tests/mod.rs; zephium-engine navigation_epoch.rs, platform/windows/mod.rs, host/mod.rs, host/construction.rs, lib.rs; desktop/src/lib.rs; frame messages/en.json, app/browser/Shell.svelte, domain/surface/surface.svelte.ts, features/tabs/lib/tab-icon.ts, features/settings/lib/keymap-model.ts; bindings.ts regenerated. Not handled (stay in Edge's viewer): octet-stream PDFs, bodies over about 123 MB, 206 responses. macOS keeps WebKit's viewer. Docs: docs/fork-pdf-reader.md.

## Evidence

Branch fix/pdf-reader merged into fix/batch17 (ed2820077). Windows: fmt, clippy -D warnings for core/ipc/app/engine/desktop, cargo tests core 560, ipc 27, app 1023, engine 476, frame check incl. 2136 unit tests, 484 component tests, build and check:styles; bindings export unchanged after merge; typecheck 0 errors after merge.
