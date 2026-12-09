<!-- dossier-format: 1 -->
# DEC-029 · Leave WebView2 native web notifications as-is for kept-running Essentials

- kind: decision
- status: approved
- created: 2026-12-07T20:15:00+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-07T20:15:00+01:00 by reynan
- valid-from: 2026-12-07T20:15:00+01:00
- task: T-618
- topic: modes,upstream-sync
- revisit-if: Real-world use in T-612 shows clicking Teams web popups while in Mail/Calendar/Work is a recurring pain point.
- history: 2026-12-07T20:15:00+01:00 reynan via reynan-claude: created
- history: 2026-12-07T20:15:00+01:00 reynan via reynan-claude: approved

## Decision

Do not intercept or replace WebView2 web notifications for kept-running Essentials (T-618 dropped).

## Reason

Intercepting ICoreWebView2_24::NotificationReceived requires patching vendor/wry (and its fork lockfiles) and rendering custom Windows toasts from untrusted page text; Calendar reminder Join (T-607) and the rail live-call return button (T-611) already cover the main call flows.

## Rejected

Take over web notification display for kept-running Essentials via a new vendor/wry NotificationReceived handler and custom focus_alerts toasts.
