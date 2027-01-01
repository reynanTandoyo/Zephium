<!-- dossier-format: 1 -->
# FND-396 · Websites cannot print: window.print is switched off on every page without a message

- kind: finding
- status: approved
- created: 2027-01-01T23:00:49+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-01T23:00:49+01:00 by reynan
- valid-from: 2027-01-01T23:00:49+01:00
- task: T-1582
- topic: security
- history: 2027-01-01T23:00:49+01:00 reynan via reynan-claude: created
- history: 2027-01-01T23:00:49+01:00 reynan via reynan-claude: approved

## Observation

Every web page's window.print and execCommand('print') do nothing (upstream's guard, because WebView2 cannot cancel a print started by a page). Print buttons on websites therefore look broken, with no message and no log line. Zephium's own Print (Ctrl+P) works differently and is not locked. Probably the reason for Booking.com's Print PDF button on 2027-01-01; that it uses window.print is not confirmed.

## Evidence

crates/zephium-engine/src/lib.rs PAGE_PRINT_DENY_SCRIPT, host/scripts.rs id 3; docs/security-model.md
