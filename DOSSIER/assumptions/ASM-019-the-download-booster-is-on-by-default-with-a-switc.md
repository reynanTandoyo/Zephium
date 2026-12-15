<!-- dossier-format: 1 -->
# ASM-019 · The download booster is on by default with a switch in Settings; private windows

- kind: assumption
- status: approved
- created: 2026-12-15T23:15:31+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T23:15:31+01:00 by reynan
- valid-from: 2026-12-15T23:15:31+01:00
- state: open
- task: T-986
- topic: modes
- settle-by: T-1002 probe and the T-1019 live check
- history: 2026-12-15T23:15:31+01:00 reynan via reynan-claude: created
- history: 2026-12-15T23:15:31+01:00 reynan via reynan-claude: approved

## Assumption

The download booster is on by default with a switch in Settings; private windows always use the normal download; unfinished boosted downloads continue after a restart (paused ones wait), so their address is kept in the profile's download_boosts table until the download ends, never logged or sent to the interface; SOCKS proxies fall back to the normal download.

## Reason

T-986 planning choices following DEC-105
