<!-- dossier-format: 1 -->
# FND-007 · Mail reading pane rendering in native WebView2 is unconfirmed

- kind: finding
- status: approved
- created: 2026-11-26T23:35:25+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:25+01:00 by reynan
- valid-from: 2026-11-26T23:35:25+01:00
- task: T-052
- topic: mail,security
- code: frame/src/features/mail
- tags: webview2,reading-pane,mail
- distinct: FND-011, DEC-017, DEC-008
- related: FND-006, FND-012
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-011
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-006
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct DEC-017
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — related FND-012
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct DEC-008

## Observation

Received mail HTML is shown in a sandbox="" srcdoc iframe; about:srcdoc is not governed by frame-src per spec, and native WebView2 rendering of it is still unconfirmed.

## Evidence

T-0028 note 2026-11-13
