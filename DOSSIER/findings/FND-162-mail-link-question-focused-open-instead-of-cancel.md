<!-- dossier-format: 1 -->
# FND-162 · Mail link question focused Open instead of Cancel

- kind: finding
- status: approved
- created: 2026-12-13T00:07:19+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T00:07:19+01:00 by reynan
- valid-from: 2026-12-13T00:07:19+01:00
- task: T-799
- topic: mail
- history: 2026-12-13T00:07:19+01:00 reynan via reynan-claude: created
- history: 2026-12-13T00:07:19+01:00 reynan via reynan-claude: approved

## Observation

The mail link question (text and target disagree, DEC-067) focused Open, so Enter followed a mismatched link; it now focuses Cancel, and the alertdialog takes tabindex -1.

## Evidence

ReadingPane component test (fixer D, batch17 commit a66b652fa)
