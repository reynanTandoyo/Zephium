<!-- dossier-format: 1 -->
# FND-407 · AI mail search ignored the search words from:, subject: and before:

- kind: finding
- status: approved
- created: 2027-01-02T02:17:23+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T02:17:23+01:00 by reynan
- valid-from: 2027-01-02T02:17:23+01:00
- task: T-1602
- topic: mail
- history: 2027-01-02T02:17:23+01:00 reynan via reynan-claude: created
- history: 2027-01-02T02:17:23+01:00 reynan via reynan-claude: approved

## Observation

The AI search over saved mail passed its words on as plain text, so from:, subject:, before: and the other search words found nothing, although Mail itself understands them. Fixed in T-1602 with the parser the Mail window uses.

## Evidence

code of ask_search before commit 614812d6
