<!-- dossier-format: 1 -->
# FND-034 · Top bar / window drag ergonomics on Windows still not optimal (New Tab and hover strip)

- kind: finding
- status: approved
- created: 2026-12-09T19:03:22+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T19:03:22+01:00 by reynan
- valid-from: 2026-12-09T19:03:22+01:00
- topic: security
- code: desktop/src/platform/windows_caption.rs, frame/src/features/newtab/components/NewTab.svelte, frame/src/app/browser/Shell.svelte
- history: 2026-12-09T19:03:22+01:00 reynan via reynan-claude: created
- history: 2026-12-09T19:03:22+01:00 reynan via reynan-claude: approved

## Observation

User Windows QA (2026-12-09, batch10): moving the window between monitors by grabbing the top bar is awkward/unintuitive because the top hover strip intercepts the top edge and New Tab has no obvious draggable titlebar strip.
