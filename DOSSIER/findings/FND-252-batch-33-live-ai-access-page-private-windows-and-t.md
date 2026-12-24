<!-- dossier-format: 1 -->
# FND-252 · Batch 33 live: AI access page, private windows and the QA port

- kind: finding
- status: approved
- created: 2026-12-24T17:23:37+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T17:23:37+01:00 by reynan
- valid-from: 2026-12-24T17:23:37+01:00
- task: T-990
- topic: ai-apps
- history: 2026-12-24T17:23:37+01:00 reynan via reynan-claude: created
- history: 2026-12-24T17:23:37+01:00 reynan via reynan-claude: approved

## Observation

PASS: Settings > AI access opens and is off by default; the switch starts the listener; Connect shows the right command; Set up for me registers Zephium in Claude Code; rights change; activity lists the connect; Stop all switches off; Disconnect asks, forgets the app and removes it from Claude Code; 16 mcp log lines hold codes only. FAIL: no app can connect (no_key, T-1170), so the read tools, refusals, the sign with a live app and Antigravity are still to be checked (T-1070 stays open). PASS T-1168: with --qa-control and a page loaded in a private window the private browser process has no debugging port and its page is not listed. T-1167 has unit and component tests; its mail could not be reached live (the Gmail account needs a new sign-in).
