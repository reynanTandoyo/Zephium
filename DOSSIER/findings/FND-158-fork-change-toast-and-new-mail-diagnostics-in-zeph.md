<!-- dossier-format: 1 -->
# FND-158 · Fork change: toast and new-mail diagnostics in zephium.log (T-798)

- kind: finding
- status: approved
- created: 2026-12-12T22:34:03+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T22:34:03+01:00 by reynan
- valid-from: 2026-12-12T22:34:03+01:00
- task: T-798
- topic: upstream-sync
- history: 2026-12-12T22:34:03+01:00 reynan via reynan-claude: created
- history: 2026-12-12T22:34:03+01:00 reynan via reynan-claude: approved

## Observation

Upstream edit desktop/src/focus_alerts.rs: windows::post writes 'notifications: ...' lines (no app id, app id not known to Start, toast refused hr=0x..., toast shown, toast thread not started) via crate::write_diagnostic instead of eprintln, and mail_notify_new logs 'mail toast requested count=N' or 'mail toast text refused'. Fork file desktop/src/mail.rs refresh_folders logs 'mail: new_mail arrived=N'. Counts and HRESULTs only, never text, addresses or URLs.

## Evidence

fix/batch17 working tree 2026-12-12, commit pending.
