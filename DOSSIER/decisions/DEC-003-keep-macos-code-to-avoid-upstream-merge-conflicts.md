<!-- dossier-format: 1 -->
# DEC-003 · Keep macOS code to avoid upstream merge conflicts

- kind: decision
- status: approved
- created: 2026-11-26T23:34:13+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:13+01:00 by reynan
- valid-from: 2026-11-26T23:34:13+01:00
- task: T-0006
- standing: yes
- topic: upstream-sync
- tags: macos,upstream-merge,conflicts
- distinct: FND-017, FND-019, DEC-014, FND-008, DEC-009
- related: DEC-013
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct FND-017
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct FND-019
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related DEC-013
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct DEC-014
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-008
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct DEC-009

## Decision

Keep the macOS code in the fork even though the fork is used on Windows only.

## Reason

Removing it (158 files, about 1,900 cfg sites) would conflict on every upstream merge.

## Rejected

Removing macOS-specific files, crates and cfg blocks (T-0006).
