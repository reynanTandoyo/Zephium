<!-- dossier-format: 1 -->
# LES-032 · A tool that passes its unit tests can still be unusable through the way the AI r

- kind: lesson
- status: approved
- created: 2026-12-28T13:16:02+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-1427
- topic: ai-apps
- approved: 2026-12-28T16:29:46+01:00 by reynan
- valid-from: 2026-12-28T16:29:46+01:00
- history: 2026-12-28T13:16:02+01:00 reynan via reynan-claude: created
- history: 2026-12-28T16:29:46+01:00 reynan via reynan-claude: approved

## Statement

A tool that passes its unit tests can still be unusable through the way the AI really calls it: call every action once through its group in the installed app, and give test tabs and events names of their own, because the AI sees only host and title.

## Valid for

AI tools of Ask Zephium and the MCP connections

## Evidence

Live test 2026-12-28: rule_add, tab actions and copy failed though 618 tests passed; 12 of 14 misses of the 60 requests were faults of the list
