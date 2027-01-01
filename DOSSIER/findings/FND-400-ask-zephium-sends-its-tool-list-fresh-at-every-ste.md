<!-- dossier-format: 1 -->
# FND-400 · Ask Zephium sends its tool list fresh at every step

- kind: finding
- status: approved
- created: 2027-01-02T00:30:12+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T00:30:12+01:00 by reynan
- valid-from: 2027-01-02T00:30:12+01:00
- task: T-1603
- topic: ai-apps
- history: 2027-01-02T00:30:12+01:00 reynan via reynan-claude: created
- history: 2027-01-02T00:30:12+01:00 reynan via reynan-claude: approved

## Observation

Claude Code reuses only about 3,300 tokens of each Ask Zephium step: the tool list and the history are one prompt block that changes at every step, so about 25,000 tokens are sent fresh each time. With the tool list in the system text a probe reused 30,218 of 31,157 tokens (2,901 before). 148 of 836 logged steps hold two model calls.

## Evidence

836 steps in the diagnostics log and one probe with claude -p, T-1603
