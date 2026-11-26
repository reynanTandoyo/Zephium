<!-- dossier-format: 1 -->
# ASM-005 · Upstream macOS changes merge and behave correctly in the fork.

- kind: assumption
- status: approved
- created: 2026-11-26T23:35:30+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:30+01:00 by reynan
- valid-from: 2026-11-26T23:35:30+01:00
- state: open
- topic: upstream-sync,testing
- history: 2026-11-26T23:35:30+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:30+01:00 reynan via reynan-claude: approved

## Assumption

Upstream macOS changes merge and behave correctly in the fork.

## Reason

This Windows PC cannot build or run macOS; the fork keeps macOS code (DEC-003) but never verifies it.

## Affects

T-141, T-154
