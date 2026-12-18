<!-- dossier-format: 1 -->
# FND-243 · Live QA driver probe: Zephium refuses WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS at startup

- kind: finding
- status: approved
- created: 2026-12-18T21:18:39+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T21:18:39+01:00 by reynan
- valid-from: 2026-12-18T21:18:39+01:00
- topic: security,testing
- history: 2026-12-18T21:18:39+01:00 reynan via reynan-claude: created
- history: 2026-12-18T21:18:39+01:00 reynan via reynan-claude: approved

## Observation

Probe 2026-12-18: starting the installed Zephium Custom with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port> shows 'Zephium couldn't start' and logs 'security: the WebView2 environment override WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS is set'. Upstream security floor (zephium-core webview2.rs SECURITY_RELEVANT_ENVIRONMENT_OVERRIDES, desktop platform/windows.rs enforce_runtime_security_floor) rejects all WebView2 loader/debugger overrides by design. A live QA driver (DEC-123) therefore needs a fork-owned, explicit QA switch in code; the upstream refusal must stay.
