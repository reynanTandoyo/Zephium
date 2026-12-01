<!-- dossier-format: 1 -->
# FND-002 · Dead end: the AppData S-1-15-3 ACE was not the startup failure cause

- kind: finding
- status: approved
- created: 2026-11-26T23:35:24+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:24+01:00 by reynan
- valid-from: 2026-11-26T23:35:24+01:00
- outcome: dead end
- task: T-0009
- topic: build-release
- tags: startup,acl,dead-end
- related: FND-001
- distinct: FND-027
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-001
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-027

## Observation

Tried: blaming the S-1-15-3 ACE on %USERPROFILE%\AppData for the Zephium Custom startup failure. Wrong theory; that ACE needs no change.

## Evidence

T-0009 note 2026-11-13
