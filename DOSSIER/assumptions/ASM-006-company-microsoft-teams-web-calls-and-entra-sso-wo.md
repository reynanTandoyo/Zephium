<!-- dossier-format: 1 -->
# ASM-006 · Company Microsoft Teams web calls and Entra SSO work inside Zephium WebView2

- kind: assumption
- status: approved
- created: 2026-12-07T00:20:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-07T00:20:27+01:00 by reynan
- valid-from: 2026-12-07T00:20:27+01:00
- state: open
- task: T-602
- topic: calendar,security
- settle-by: T-612 native Windows QA on compiled Zephium Custom with reynan's company Teams account (sign-in, mic/camera/screen-share, background incoming call); if blocked, calendar.teams_join_target=desktop_app (msteams://) is the fallback.
- history: 2026-12-07T00:20:27+01:00 reynan via reynan-claude: created
- history: 2026-12-07T00:20:27+01:00 reynan via reynan-claude: approved

## Assumption

The company's Microsoft Teams tenant permits browser-based Teams calls, mic/camera/screen-share and Entra ID SSO inside Zephium Custom's WebView2 on Windows.

## Reason

Corporate Conditional Access or Intune policies can restrict Teams web to managed Edge/Chrome profiles, and cannot be verified by mocks or Chromium component tests.

## Affects

T-602, T-604, T-607, T-609, T-612
