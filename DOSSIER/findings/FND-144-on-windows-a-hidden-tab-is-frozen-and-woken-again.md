<!-- dossier-format: 1 -->
# FND-144 · On Windows a hidden tab is frozen and woken again on every 30 s maintenance tick

- kind: finding
- status: approved
- created: 2026-12-12T13:31:29+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T13:31:29+01:00 by reynan
- valid-from: 2026-12-12T13:31:29+01:00
- task: T-785
- topic: modes
- history: 2026-12-12T13:31:29+01:00 reynan via reynan-claude: created
- history: 2026-12-12T13:31:29+01:00 reynan via reynan-claude: approved

## Observation

On Windows a hidden tab is frozen and woken again on every 30 s maintenance tick while sleeping tabs are on

## Evidence

zephium.log 2026-12-12 13:22-13:29, Zephium Custom batch16: "sleep: N tabs frozen" alternates 0/1 then 1/2 every 30 s; the visible tab list stays steady, so the flipping tab is hidden (likely an Essentials page)
