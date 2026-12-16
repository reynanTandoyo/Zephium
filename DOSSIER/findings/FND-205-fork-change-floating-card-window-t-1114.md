<!-- dossier-format: 1 -->
# FND-205 · Fork change: floating card window (T-1114)

- kind: finding
- status: approved
- created: 2026-12-16T22:15:07+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-16T22:15:07+01:00 by reynan
- valid-from: 2026-12-16T22:15:07+01:00
- task: T-1116
- topic: upstream-sync
- history: 2026-12-16T22:15:07+01:00 reynan via reynan-claude: created
- history: 2026-12-16T22:15:07+01:00 reynan via reynan-claude: approved

## Observation

Fork-only files: desktop/src/float_card.rs, desktop/src/float_card/geometry.rs (later float_card/macos.rs, desktop/capabilities/float.json, frame/float.html, frame/src/entries/float.ts, frame/vite.float.config.ts, frame/src/styles/float.css, frame/src/app/float/, frame/src/domain/surface/float-card.ts, frame/src/features/address/components/PageQrCard.svelte). Edits to upstream files: desktop/src/lib.rs (mod float_card; CallerPolicy::Float and MainOrFloat; later the four float_card_* commands, AnyChrome and emit_ui_command fan-out, chrome_modal closing the float); crates/zephium-app api/actor/shell (Command::PageRegion); frame package.json, bootstrap-report.ts, bundle-budgets.json, desktop/src/frame_sources.rs, Shell.svelte. Why: web pages are native views above the frame, so small cards (QR first) float over the visible page in one reused privileged 'float' window (DEC-119). Merge note: keep the caller policies and command registrations when upstream changes lib.rs.
