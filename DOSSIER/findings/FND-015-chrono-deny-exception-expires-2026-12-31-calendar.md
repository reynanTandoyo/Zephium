<!-- dossier-format: 1 -->
# FND-015 · chrono deny exception expires 2026-12-31; calendar must move to jiff

- kind: finding
- status: approved
- created: 2026-11-26T23:35:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:26+01:00 by reynan
- valid-from: 2026-11-26T23:35:26+01:00
- task: T-157
- topic: calendar,security,upstream-sync
- code: crates/zephium-calendar
- tags: chrono,jiff,deny,deadline
- distinct: DEC-006, FND-025, FND-012, FND-006
- related: ASM-003
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct DEC-006
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related ASM-003
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-025
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-012
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-006

## Observation

Upstream added a cargo-deny exception for RUSTSEC-2026-0543 (chrono unmaintained) that expires on 2026-12-31 and moved zephium-app to jiff (c8c2bc485); zephium-calendar still uses chrono and chrono-tz directly and re-exports chrono, so cargo deny fails after that date until T-157 is done.

## Evidence

upstream-merge-report.md section 1 and 3.3; T-157
