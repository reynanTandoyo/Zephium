<!-- dossier-format: 1 -->
# DEC-050 · Add thinking/reasoning level dropdown to Ask Zephium AI panel model picker

- kind: decision
- status: approved
- created: 2026-12-09T21:41:34+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:41:34+01:00 by reynan
- valid-from: 2026-12-09T21:41:34+01:00
- topic: ai-apps
- code: frame/src/features/assist/components/Composer.svelte, frame/src/features/work/components/bar/ModelPicker.svelte, crates/zephium-page-assist
- history: 2026-12-09T21:41:34+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:41:34+01:00 reynan via reynan-claude: approved

## Decision

Add thinking/reasoning effort level selection (dropdown, matching Work's ModelPicker) to the Ask Zephium AI panel model picker and wire it through page-assist so users can choose Low/Medium/High/XHigh/Max.

## Reason

User Windows QA (2026-12-09, batch12, media_1796848848928_f09c6453.jpg, media_1796848857619_c3572120.jpg): the Ask Zephium AI panel lets users pick a model (Claude Code / Antigravity) but has no thinking/reasoning level dropdown (Low / Medium / High / XHigh / Max) like Work's ModelPicker.
