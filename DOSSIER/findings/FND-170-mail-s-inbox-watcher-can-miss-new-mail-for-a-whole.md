<!-- dossier-format: 1 -->
# FND-170 · Mail's inbox watcher can miss new mail for a whole session (silent IDLE drop, no re-check after renewal)

- kind: finding
- status: approved
- created: 2026-12-13T10:02:38+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T10:02:38+01:00 by reynan
- valid-from: 2026-12-13T10:02:38+01:00
- task: T-811
- topic: mail
- history: 2026-12-13T10:02:38+01:00 reynan via reynan-claude: created
- history: 2026-12-13T10:02:38+01:00 reynan via reynan-claude: approved

## Observation

2026-12-13 on the installed build: a mail from the person's Gmail to itself (09:48) sat unread in the Inbox for 5+ minutes with no 'mail: new_mail arrived' and no toast, while the earlier session logged new_mail and 'toast shown' for the Spotify mails. Cause in desktop/src/mail.rs watch_loop: one IDLE waits up to 25 minutes (zephium-mail IDLE_RENEW); a connection dropped silently by a VPN or router hears nothing, and after a renewal or a failed wait the loop went straight back to IDLE without reading the folder, so mail that came in the gap was never announced. Watcher failures were not logged. Fix: IDLE_RENEW 4 minutes; after an Idle renewal or a failed wait the watcher reads the folder (refresh_folders, which raises new_mail) before waiting again; failures log 'mail: watch failed kind=<short error>'.
