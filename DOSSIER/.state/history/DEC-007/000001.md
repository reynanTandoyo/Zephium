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
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved

## Decision

After the upstream merge, the saved Mail, Calendar and OAuth secrets (prefixes app.zephium.mail|, app.zephium.calendar|, app.zephium.oauth| and their chunk entries) are moved once into the new per-identity vault area, for app.zephium.custom only. AI keys and MCP secrets are not copied; they are entered again.

## Reason

Upstream 0d2bf70d1 namespaces vault targets per build identity, so Zephium Custom would no longer see its saved secrets; AI keys and MCP secrets are shared with the installed official Zephium and must not be taken.
