<!-- dossier-format: 1 -->
# FND-256 · Fork change: AI apps server stages 2 to 4 in Rust (T-991, T-992, T-993)

- kind: finding
- status: approved
- created: 2026-12-24T18:34:58+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T18:34:58+01:00 by reynan
- valid-from: 2026-12-24T18:34:58+01:00
- task: T-1090
- topic: upstream-sync
- history: 2026-12-24T18:34:58+01:00 reynan via reynan-claude: created
- history: 2026-12-24T18:34:58+01:00 reynan via reynan-claude: approved

## Observation

Fork-only files: desktop/src/mcp_server/approvals_ui.rs, undo.rs, agent_tab.rs, tools/mail_write.rs, tools/browse_act.rs, tools/browse_classify.rs, and crates/zephium-mail/src/compose_reply.rs. Edits to files upstream also has: desktop/src/page_assist.rs (accessor page_port next to read_tab_text), desktop/src/lib.rs (command and event registrations), crates/zephium-mail/src/lib.rs (module), desktop/src/mail.rs ask_tools (copy, flag state, compose, save and send a draft), desktop/src/float_card.rs (approval kind). Merge note: keep the registrations in lib.rs and the page_port accessor; everything outward still goes through the approval broker in mcp_server/handler.rs.
