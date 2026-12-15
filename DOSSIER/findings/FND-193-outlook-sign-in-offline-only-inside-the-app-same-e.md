<!-- dossier-format: 1 -->
# FND-193 · Outlook sign-in offline only inside the app; same exchange works standalone

- kind: finding
- status: approved
- created: 2026-12-15T08:59:56+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T08:59:56+01:00 by reynan
- valid-from: 2026-12-15T08:59:56+01:00
- task: T-971
- machine: windows
- topic: oauth
- history: 2026-12-15T08:59:56+01:00 reynan via reynan-claude: created
- history: 2026-12-15T08:59:56+01:00 reynan via reynan-claude: approved

## Observation

Outlook (personal Microsoft account) sign-in in installed Zephium Custom d2e1a4ad3 fails with oauth category=offline about 3 s after the browser opens, twice on 2026-12-15; the consent completes and the loopback shows 'return to Zephium'. Standalone probes with the same built-in client ID, redirect form, scopes and exchange form succeed (HTTP 200, access + refresh + id token), both with Python urllib and with reqwest 0.13.4 rustls pinned to the workspace Cargo.lock and the desktop feature set (http2 on, MS answers HTTP/1.1). No proxy env or system proxy. Cause therefore lies inside the running app; T-971 adds token_post stage/cause and provider_status lines to find it.
