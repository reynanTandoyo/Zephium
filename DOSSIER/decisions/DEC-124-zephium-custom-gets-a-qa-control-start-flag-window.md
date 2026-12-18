<!-- dossier-format: 1 -->
# DEC-124 · Zephium Custom gets a --qa-control start flag (Windows, fork-only): only when st

- kind: decision
- status: approved
- created: 2026-12-18T21:20:28+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T21:20:28+01:00 by reynan
- valid-from: 2026-12-18T21:20:28+01:00
- topic: security,testing
- supersedes: DEC-123
- history: 2026-12-18T21:20:28+01:00 reynan via reynan-claude: created
- history: 2026-12-18T21:20:28+01:00 reynan via reynan-claude: approved

## Decision

Zephium Custom gets a --qa-control start flag (Windows, fork-only): only when started with it, Zephium opens the WebView2 remote debugging port on 127.0.0.1 with a random port, shows a visible 'QA control on' sign and logs one line; normal starts never open it; closing Zephium ends it. The live-check script starts Zephium with the flag and drives the checklist through Playwright.

## Reason

Live QA by pixel clicking is slow; WebView2 environment overrides are refused at startup by the upstream security floor (FND-243), so the switch must be Zephium's own.
