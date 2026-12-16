<!-- dossier-format: 1 -->
# ASM-021 · The QR card shows inside the Site information card in the sidebar (page stays vi

- kind: assumption
- status: approved
- created: 2026-12-16T21:38:08+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-16T21:38:08+01:00 by reynan
- valid-from: 2026-12-16T21:38:08+01:00
- state: wrong
- task: T-1104
- topic: modes
- settle-by: reynan's reaction in the T-1113 live check
- refuted: 2026-12-16T21:52:28+01:00 by reynan
- valid-until: 2026-12-16T21:52:28+01:00
- history: 2026-12-16T21:38:08+01:00 reynan via reynan-claude: created
- history: 2026-12-16T21:38:08+01:00 reynan via reynan-claude: approved
- history: 2026-12-16T21:52:28+01:00 reynan via reynan-claude: refuted

## Assumption

The QR card shows inside the Site information card in the sidebar (page stays visible); only without a sidebar (mode pages) does a centred dialog that hides the page appear.

## Reason

The native page window covers everything the frame draws over it, so a card over the page area needs the page hidden; the sidebar is the only place beside a visible page.

## Affects

T-1104,T-1105

## Confirmation

reynan, 2026-12-16: chose a floating card window over the page instead of the sidebar (DEC-119)
