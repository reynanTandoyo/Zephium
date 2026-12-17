<!-- dossier-format: 1 -->
# FND-215 · Screenshot Save hangs before the save_screenshot command is reached (live, batch 27)

- kind: finding
- status: approved
- created: 2026-12-17T12:54:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T12:54:46+01:00 by reynan
- valid-from: 2026-12-17T12:54:46+01:00
- task: T-1132
- topic: modes
- history: 2026-12-17T12:54:46+01:00 reynan via reynan-claude: created
- history: 2026-12-17T12:54:46+01:00 reynan via reynan-claude: approved

## Observation

Live check batch 27 (2026-12-17, build 795803c0, Windows 11): screenshot editor Save still opens no dialog. The Save button stays pending and the save_screenshot Rust command is never reached: the log has no 'screenshot: dialog opening' line though the installed exe contains it, and there is no panic. The T-1126 fix (rfd dialog on a blocking thread) never ran; the hang is before the command, in the IPC call carrying a ~320 KB PNG data URL. Same symptom as batch 26 (FND-207), so the earlier cause was wrong.

## Evidence

zephium-diagnostics.log session -11680: captured line, then nothing; wins2.ps1 shows no visible #32770; target/plan27/s5-s7.jpg
