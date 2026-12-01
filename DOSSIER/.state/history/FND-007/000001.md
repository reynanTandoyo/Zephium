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
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: approved

## Observation

Received mail HTML is shown in a sandbox="" srcdoc iframe; about:srcdoc is not governed by frame-src per spec, and native WebView2 rendering of it is still unconfirmed.

## Evidence

T-0028 note 2026-11-13
