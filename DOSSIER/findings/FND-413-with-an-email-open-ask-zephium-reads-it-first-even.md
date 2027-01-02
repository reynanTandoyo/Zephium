<!-- dossier-format: 1 -->
# FND-413 · With an email open, Ask Zephium reads it first even for other mail jobs

- kind: finding
- status: approved
- created: 2027-01-02T04:03:25+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T04:03:25+01:00 by reynan
- valid-from: 2027-01-02T04:03:25+01:00
- task: T-1626
- topic: ai-apps
- history: 2027-01-02T04:03:25+01:00 reynan via reynan-claude: created
- history: 2027-01-02T04:03:25+01:00 reynan via reynan-claude: approved

## Observation

The hint that an email is open makes the model call mail_open_now although the job names another folder. It costs one step of about 1.3 s.

## Evidence

diagnostics log of the live check, 2027-01-02: mail_open_now before mail_search and before mail_move
