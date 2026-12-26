<!-- dossier-format: 1 -->
# FND-305 · WebView2 never shows its own question for notifications: the app must answer Per

- kind: finding
- status: approved
- created: 2026-12-26T06:51:58+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T06:51:58+01:00 by reynan
- valid-from: 2026-12-26T06:51:58+01:00
- task: T-1240
- topic: security
- history: 2026-12-26T06:51:58+01:00 reynan via reynan-claude: created
- history: 2026-12-26T06:51:58+01:00 reynan via reynan-claude: approved

## Observation

WebView2 never shows its own question for notifications: the app must answer PermissionRequested itself, otherwise the request is refused

## Evidence

Microsoft Learn, CoreWebView2PermissionKind: no browser permission prompt will be shown for notification requests; click test on the installed app
