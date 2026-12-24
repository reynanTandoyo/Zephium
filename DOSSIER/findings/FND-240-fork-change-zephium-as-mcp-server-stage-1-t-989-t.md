<!-- dossier-format: 1 -->
# FND-240 · Fork change: Zephium as MCP server, stage 1 (T-989/T-990)

- kind: finding
- status: approved
- created: 2026-12-18T16:16:32+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T16:16:32+01:00 by reynan
- valid-from: 2026-12-18T16:16:32+01:00
- task: T-990
- topic: upstream-sync,ai-apps
- history: 2026-12-18T16:16:32+01:00 reynan via reynan-claude: created
- history: 2026-12-18T16:16:32+01:00 reynan via reynan-claude: approved
- history: 2026-12-24T16:05:26+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Fork-only: crates/zephium-core/src/mcp_server.rs; crates/zephium-ipc/src/mcp_server.rs; crates/zephium-mcp/src/server/ (keys, handshake, endpoint + endpoint_windows named pipe, policy, approvals, limits) behind the new 'server' feature; crates/zephium-store mcp_server_v16.sql (FORK_META v16, fingerprint 0xf5d1_b9c9_9010_2737, not in upstream META, LES-002), hub/mcp_server.rs, actor/mcp_server.rs; desktop/src/mcp_server/ (mod, sessions, credentials, handler, tools/*); docs/fork-mcp-server.md. Upstream edits (hooks): core lib.rs and ports/store.rs (default-None Store methods); ipc lib.rs; zephium-mcp Cargo.toml, lib.rs, local_server.rs; store actor.rs, fork_migrations.rs, hub/mod.rs, hub/deletion.rs (profile purge); desktop Cargo.toml (zephium-mcp server feature), lib.rs (install and command registration), mail.rs (ask_accounts/ask_folders/ask_recent read helpers); docs/fork-ai-agent.md section 4. Merge note: FORK_META numbering continues after v16; keep the server feature off for macOS builds (Windows-only, DEC-121). Frame part (batch 33): fork-only frame/src/domain/mcp-server/ (McpServerSession), frame/src/features/ai-access/ (always-visible sign with Stop all, T-1100), frame/src/features/settings/components/sections/McpServerPage.svelte (Settings > AI access, section id mcp-server, hidden on macOS, T-1067). Upstream edits: frame/src/shared/ipc/native-events.ts (mcpServerChanged), Sidebar.svelte (optional sign snippet), app/browser/Shell.svelte (session, sign snippet, openAiAccessSettings: a feature may not import another feature), Settings.svelte, settings-model.ts, settings-state.svelte.ts (PAGES), messages in 13 languages.
