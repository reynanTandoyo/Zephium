<!-- dossier-format: 1 -->
# DEC-030 · Password manager card grid top switch is the master Use password managers switch

- kind: decision
- status: approved
- created: 2026-12-07T20:15:00+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-07T20:15:00+01:00 by reynan
- valid-from: 2026-12-07T20:15:00+01:00
- task: T-318
- topic: security,modes
- code: frame/src/features/settings/components/PasswordManagerGroup.svelte
- history: 2026-12-07T20:15:00+01:00 reynan via reynan-claude: created
- history: 2026-12-07T20:15:00+01:00 reynan via reynan-claude: approved

## Decision

In Settings > Privacy & security > Password manager (T-318), the wide row above the card grid holds the master 'Use password managers' switch (Option 1).

## Reason

Clarifies the open question in T-318: the shared switch above the card grid controls enabling/disabling all installed password managers at once.

## Rejected

Making the top shared switch control Show buttons in the sidebar.
