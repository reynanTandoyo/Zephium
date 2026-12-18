<!-- dossier-format: 1 -->
# DEC-123 · Live QA may open the WebView2 remote debugging port on the installed Zephium Cus

- kind: decision
- status: superseded
- created: 2026-12-18T21:04:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T21:04:26+01:00 by reynan
- valid-from: 2026-12-18T21:04:26+01:00
- topic: security,testing
- valid-until: 2026-12-18T21:20:28+01:00
- superseded-by: DEC-124
- history: 2026-12-18T21:04:26+01:00 reynan via reynan-claude: created
- history: 2026-12-18T21:04:26+01:00 reynan via reynan-claude: approved
- history: 2026-12-18T21:20:28+01:00 reynan via reynan-claude: superseded — by DEC-124

## Decision

Live QA may open the WebView2 remote debugging port on the installed Zephium Custom only for a QA session: only when the live-check script starts Zephium with a QA environment variable, bound to 127.0.0.1 on a random port, closed when the session ends; never in normal starts.

## Reason

Live QA by pixel clicking takes 20-40 min per batch and misclicks; a CDP driver needs the WebView2 debugging port, which has no authentication.
