<!-- dossier-format: 1 -->
# FND-314 · Screenshot toolbar: visible and full page use the same toolbar code; it is drawn

- kind: finding
- status: approved
- created: 2026-12-26T11:27:56+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T11:27:56+01:00 by reynan
- valid-from: 2026-12-26T11:27:56+01:00
- task: T-1247
- topic: modes
- history: 2026-12-26T11:27:56+01:00 reynan via reynan-claude: created
- history: 2026-12-26T11:27:56+01:00 reynan via reynan-claude: approved

## Observation

Screenshot toolbar: visible and full page use the same toolbar code; it is drawn only once the picture has arrived. Separate fault: an answer that comes late opens the editor even after a cancel, and with two captures running their kinds get mixed.

## Evidence

screenshot-store.svelte.ts onCaptured; engine_events.rs EngineEvent::Captured; operations.rs operation_screenshot; live picture of 2026-12-26 with the toolbar over a full page
