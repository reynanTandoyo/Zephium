<!-- dossier-format: 1 -->
# FND-159 · No Windows toast appeared for new mail on 2026-12-12 although the Mail badge cou

- kind: finding
- status: approved
- created: 2026-12-12T22:34:08+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T22:34:08+01:00 by reynan
- valid-from: 2026-12-12T22:34:08+01:00
- task: T-798
- topic: mail
- history: 2026-12-12T22:34:08+01:00 reynan via reynan-claude: created
- history: 2026-12-12T22:34:08+01:00 reynan via reynan-claude: approved

## Observation

No Windows toast appeared for new mail on 2026-12-12 although the Mail badge counted it; Windows itself shows a toast posted under app.zephium.custom and the Start Apps-folder lookup of that id succeeds in MTA and STA, so the gap is inside Zephium and was invisible because toast errors went to eprintln

## Evidence

QA 22:13 mail Gmail->company, badge 'Mail, 1 unread' in Browse with Explorer in front, no Notifications\Settings\app.zephium.custom key; PowerShell probe toast under app.zephium.custom shown at 22:26; SHCreateItemInKnownFolder hr=0 for app.zephium.custom
