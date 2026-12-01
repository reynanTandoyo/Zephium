<!-- dossier-format: 1 -->
# FND-026 · Vault carry-over v1 would have deleted Zephium Dev secrets

- kind: finding
- status: approved
- created: 2026-11-27T17:56:05+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-27T17:56:05+01:00 by reynan
- valid-from: 2026-11-27T17:56:05+01:00
- task: T-151
- topic: vault,upstream-sync
- code: crates/zephium-credentials/src/fork_adopt.rs
- tags: credential-manager,zephium-dev,vault,review
- related: DEC-007, FND-016
- distinct: FND-014, FND-010
- history: 2026-11-27T17:56:05+01:00 reynan via reynan-claude: created
- history: 2026-11-27T17:56:05+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-007
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-016
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-014
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-010

## Observation

The first T-151 vault carry-over (167ad7f37 on the upstream merge branch) moved every plain app.zephium.mail|, calendar| and oauth| entry into the app.zephium.custom namespace and deleted the plain entry. Zephium Dev (app.zephium.dev) keeps plain target names after upstream 0d2bf70d1 and used the same plain names before, so its Mail, Calendar and OAuth secrets would have been deleted. Sent back to copy without deleting.

## Evidence

Coordinator review of crates/zephium-credentials/src/fork_adopt.rs on reynanTandoyo/w14-upstream, 2026-11-27
