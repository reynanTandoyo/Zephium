<!-- dossier-format: 1 -->
# FND-012 · Known open limits of Mail and Calendar

- kind: finding
- status: approved
- created: 2026-11-26T23:35:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:26+01:00 by reynan
- valid-from: 2026-11-26T23:35:26+01:00
- topic: mail,calendar,security
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: approved

## Observation

Known limits still open: mail Sign-in failed state is in memory only (T-059); an instance-only invitation into a stored series rebuilds that override from the model (T-064); Google and Microsoft calendars cannot store accepted invitations (T-061); Microsoft occurrences cannot be edited one by one (T-062); clicking a mail or reminder toast does not open Zephium on it (T-058); the mail cache is unencrypted in the meta database (T-055); private-address redirect checks use the literal host, not DNS (T-060).

## Evidence

TODO.md open milestones T-055..T-064
