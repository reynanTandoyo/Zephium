<!-- dossier-format: 1 -->
# FND-399 · AI email jobs are slow because of many AI steps, not because of slow tools

- kind: finding
- status: approved
- created: 2027-01-02T00:13:30+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T00:13:30+01:00 by reynan
- valid-from: 2027-01-02T00:13:30+01:00
- task: T-1597
- topic: ai-apps
- history: 2027-01-02T00:13:30+01:00 reynan via reynan-claude: created
- history: 2027-01-02T00:13:30+01:00 reynan via reynan-claude: approved

## Observation

The mail tools of outside apps answer in 1 to 550 ms on average for reading and moving; a step of the AI takes about 3 seconds. 40 of 85 jobs begin by listing accounts or folders, 14 of 91 searches are refused for an argument, a search gives at most 20 emails, and naming the emails to move to Trash costs about 1,500 tokens and 9 seconds a call. The longest clean-up took 18 minutes (waiting for the person included).

## Evidence

zephium-diagnostics logs 2026-12-26 to 2027-01-02: 85 replies with mail tools, 91 searches, 44 mail_trash calls
