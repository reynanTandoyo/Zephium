<!-- dossier-format: 1 -->
# FND-216 · Float card ghost survives the T-1127 fix: Windows re-shows the owned popup after our hide

- kind: finding
- status: approved
- created: 2026-12-17T12:56:11+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T12:56:11+01:00 by reynan
- valid-from: 2026-12-17T12:56:11+01:00
- task: T-1133
- topic: modes
- history: 2026-12-17T12:56:11+01:00 reynan via reynan-claude: created
- history: 2026-12-17T12:56:11+01:00 reynan via reynan-claude: approved

## Observation

Live check batch 27 (2026-12-17, build 795803c0): the T-1127 fix does not stop the empty float card from coming back after minimise and restore. hide_if_idle runs and logs 'hid a stray window' four times, but the float window is visible afterwards. Windows re-shows an owned popup it hid on owner minimise (SW_PARENTCLOSING) when the owner opens again, after our hide. Same symptom as FND-208.

## Evidence

diagnostics session -11680: 'closed owner-minimised', 'hid a stray window' x4, wins.ps1 shows the 296x348 window visible; target/plan27/q2.jpg
