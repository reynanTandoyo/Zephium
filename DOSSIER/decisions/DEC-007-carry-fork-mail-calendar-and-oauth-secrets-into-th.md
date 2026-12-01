<!-- dossier-format: 1 -->
# DEC-007 · Carry fork Mail, Calendar and OAuth secrets into the per-identity vault once

- kind: decision
- status: approved
- created: 2026-11-26T23:34:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:14+01:00 by reynan
- valid-from: 2026-11-26T23:34:14+01:00
- task: T-151
- topic: vault,upstream-sync
- code: crates/zephium-credentials, desktop/src/lib.rs
- tags: credential-manager,vault,secrets,upstream-merge
- related: FND-026, FND-016
- distinct: FND-014, DEC-006, FND-006, FND-001, FND-012, DEC-001
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-026
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct FND-014
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct DEC-006
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct FND-006
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related FND-016
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-001
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-012
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct DEC-001

## Decision

After the upstream merge, the saved Mail, Calendar and OAuth secrets (prefixes app.zephium.mail|, app.zephium.calendar|, app.zephium.oauth| and their chunk entries) are moved once into the new per-identity vault area, for app.zephium.custom only. AI keys and MCP secrets are not copied; they are entered again.

## Reason

Upstream 0d2bf70d1 namespaces vault targets per build identity, so Zephium Custom would no longer see its saved secrets; AI keys and MCP secrets are shared with the installed official Zephium and must not be taken.
