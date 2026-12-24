<!-- dossier-format: 1 -->
# FND-255 · An AI app's approval card cannot be drawn in the main window: web pages are nati

- kind: finding
- status: approved
- created: 2026-12-24T18:32:37+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T18:32:37+01:00 by reynan
- valid-from: 2026-12-24T18:32:37+01:00
- task: T-1078
- topic: ai-apps
- history: 2026-12-24T18:32:37+01:00 reynan via reynan-claude: created
- history: 2026-12-24T18:32:37+01:00 reynan via reynan-claude: approved

## Observation

An AI app's approval card cannot be drawn in the main window: web pages are native views above the frame. It uses the float window (DEC-119); closing that card is no answer, so a line over the tab list opens it again while the request waits.

## Evidence

Shell.svelte and float_card.rs read on 2026-12-24; Rust side committed for T-1073 (FloatCardV1::Approval, MainOrFloat callers).
