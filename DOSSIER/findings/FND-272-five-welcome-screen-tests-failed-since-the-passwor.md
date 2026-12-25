<!-- dossier-format: 1 -->
# FND-272 · Five welcome screen tests failed since the password manager and VPN steps were a

- kind: finding
- status: approved
- created: 2026-12-25T12:25:11+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T12:25:11+01:00 by reynan
- valid-from: 2026-12-25T12:25:11+01:00
- task: T-1189
- topic: testing
- history: 2026-12-25T12:25:11+01:00 reynan via reynan-claude: created
- history: 2026-12-25T12:25:11+01:00 reynan via reynan-claude: approved

## Observation

Five welcome screen tests failed since the password manager and VPN steps were added in December, because they counted clicks; walkTo(name) now goes to a step by its name. The welcome screen stayed stable for 60 s on the Work step (constant elements, animations and memory).

## Evidence

commit 74a3819ce, phase run test 2026-12-25
