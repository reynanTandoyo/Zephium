<!-- dossier-format: 1 -->
# LES-028 · A frame change is only ready for the installer when the frame build has run: the

- kind: lesson
- status: approved
- created: 2026-12-25T00:44:22+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-1184
- topic: testing
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-25T00:44:22+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

A frame change is only ready for the installer when the frame build has run: the startup bundle has a size budget that no unit or component test checks. Load what is not needed at start on demand instead of raising the budget.

## Valid for

changes under frame/src that the browser start imports, here Shell.svelte and its features

## Evidence

Batch 36: the build stopped 2.5 KB over the budget after a full test phase; phase-test.ps1 has a frame-build step since f7e2e8e36
