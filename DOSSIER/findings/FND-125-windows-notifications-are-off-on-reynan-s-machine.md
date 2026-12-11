<!-- dossier-format: 1 -->
# FND-125 · Windows notifications are off on reynan's machine, so Zephium toasts cannot show

- kind: finding
- status: approved
- created: 2026-12-11T10:07:04+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:07:04+01:00 by reynan
- valid-from: 2026-12-11T10:07:04+01:00
- task: T-089
- topic: calendar
- history: 2026-12-11T10:07:04+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:07:04+01:00 reynan via reynan-claude: approved

## Observation

On reynan's Windows 11 machine, Windows notifications are switched off for the user (HKCU PushNotifications ToastEnabled=0), so no Zephium toast (calendar reminder, new mail, Teams) can appear. A calendar event at 10:10 with a 5-minute reminder showed nothing on screen in captures every 3 s from 10:04:30 to 10:06:30 (2026-12-11, batch14). Zephium does not appear under the per-app Notifications settings yet. Toast checks (T-089, T-091, T-097) need reynan to turn notifications on first; agents do not change system settings.

## Evidence

registry read HKCU PushNotifications ToastEnabled=0; screen captures every 3 s 10:04:30-10:06:27
