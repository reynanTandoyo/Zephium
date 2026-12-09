<!-- dossier-format: 1 -->
# LES-010 · When loopback (127.0.0.1) network tests fail on this PC while the code is unchan

- kind: lesson
- status: approved
- created: 2026-11-27T17:27:11+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-162
- topic: oauth,testing
- tags: adguard,loopback,oauth,tests
- related: FND-022
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-27T17:27:11+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-022
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Statement

When loopback (127.0.0.1) network tests fail on this PC while the code is unchanged, check local traffic filters first: AdGuard localhost filtering rewrote and reset the test connections. Keep AdGuard Filter localhost off for development and for the real OAuth sign-in redirect.

## Valid for

This Windows PC with AdGuard installed; loopback HTTP tests and the OAuth loopback listener

## Evidence

T-162: zephium-oauth tests failed 5/5 runs with AdGuard filtering localhost, passed 47/47 in 3/3 runs after the user switched Filter localhost off (2026-11-27)
