<!-- dossier-format: 1 -->
# DEC-002 · No fork releases or automatic updates; installers are handed out by hand

- kind: decision
- status: superseded
- created: 2026-11-26T23:34:13+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:13+01:00 by reynan
- valid-from: 2026-11-26T23:34:13+01:00
- task: T-0004
- standing: yes
- topic: build-release
- code: desktop/tauri.custom.conf.json
- tags: updater,installer,releases
- related: DEC-001
- valid-until: 2026-12-30T19:31:33+01:00
- superseded-by: DEC-155
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related DEC-001
- history: 2026-12-30T19:31:33+01:00 reynan via reynan-claude: superseded — by DEC-155

## Decision

No fork releases and no automatic updates: colleagues get the new setup .exe by hand. The custom updater stays pointed at the empty fork releases, and upstream switching the updater off for app.zephium.custom (17079585a) is accepted.

## Reason

Releases would need a minisign key pair, a pubkey in tauri.custom.conf.json and published latest.json; not worth it for a few colleagues.

## Rejected

Publishing signed fork releases with latest.json: needs key management and a release process.
