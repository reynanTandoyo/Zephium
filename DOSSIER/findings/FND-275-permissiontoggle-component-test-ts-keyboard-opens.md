<!-- dossier-format: 1 -->
# FND-275 · PermissionToggle.component.test.ts (keyboard opens, chooses and closes the menu)

- kind: finding
- status: approved
- created: 2026-12-25T15:36:40+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T15:36:40+01:00 by reynan
- valid-from: 2026-12-25T15:36:40+01:00
- topic: testing
- history: 2026-12-25T15:36:40+01:00 reynan via reynan-claude: created
- history: 2026-12-25T15:36:40+01:00 reynan via reynan-claude: approved

## Observation

PermissionToggle.component.test.ts (keyboard opens, chooses and closes the menu) can fail under load: the focus after ArrowDown is not there in time

## Evidence

phase run test 2026-12-25: 1 of 122 failed at line 239; alone 3 x 10 of 10 pass, and the repeated official run passed; no code of it changed.
