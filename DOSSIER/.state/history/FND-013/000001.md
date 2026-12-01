<!-- dossier-format: 1 -->
# FND-013 · lettre message builder is off because of the quoted_printable licence

- kind: finding
- status: approved
- created: 2026-11-26T23:35:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:26+01:00 by reynan
- valid-from: 2026-11-26T23:35:26+01:00
- task: T-0029
- topic: mail,security
- code: crates/zephium-mail
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: approved

## Observation

lettre own message builder is not enabled because it pulls quoted_printable (0BSD), which deny.toml does not allow; composing uses mail-builder instead.

## Evidence

CLAUDE.md fork table, Mail engine row
