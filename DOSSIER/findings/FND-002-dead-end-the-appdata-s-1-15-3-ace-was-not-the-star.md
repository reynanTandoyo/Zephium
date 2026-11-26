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
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: approved

## Observation

Tried: blaming the S-1-15-3 ACE on %USERPROFILE%\AppData for the Zephium Custom startup failure. Wrong theory; that ACE needs no change.

## Evidence

T-0009 note 2026-11-13
