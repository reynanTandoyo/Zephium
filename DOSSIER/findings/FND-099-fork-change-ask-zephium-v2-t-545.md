<!-- dossier-format: 1 -->
# FND-099 · Fork change: Ask Zephium v2 (T-545)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-545
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Ask Zephium v2 (T-545)

`docs/fork-ask-zephium.md`; `crates/zephium-sandbox` (Windows AppContainer and Job Object runner, Python lookup without running it, private runtime copy, per-chat scratch); `crates/zephium-store` `assist_sessions.rs` and `assist_sessions_v8.sql` (`FORK_META` v8) plus `assist_cli_session_v9.sql` (`FORK_META` v9) and the small edits in `actor.rs` and `hub/deletion.rs`; `crates/zephium-page-assist` `context.rs`, `compact.rs` and the edits in `conversation.rs` and `prompt.rs`; `crates/zephium-work-composition` `page_assist/permission.rs`, `page_assist/app_tools.rs`, `page_assist/app_run.rs`, `page_assist/session_port.rs`, `page_assist/undo.rs` and the edits in `mod.rs`, `agent.rs`, `port.rs`; `crates/zephium-ipc` `page_assist.rs` additions; `crates/zephium-cli-models` `stream.rs`, `session.rs` and the `on_line`/session edits in `spawn.rs` and `client.rs`; `desktop` `assist_store.rs`, `assist_v2.rs`, `assist_sandbox.rs`, `assist_tools/*` and the edits in `lib.rs`, `page_assist.rs`, `pdf.rs`, `mail.rs`, `calendar.rs`; `frame` `features/assist` `ChatTabs`, `PermissionToggle`, `ContextMeter`, `ToolBlock`, `SessionStatus`, `MailProposals`, `features/settings` `AutoSendConfirm` and the Ask rows; the `assist.*` preferences and the `ask2_*` messages. Decisions the person may want to change: Mail answers are never saved; destructive and outward actions ask even in Always allow; tainted chats ask before every change; PDF tools are read-only; Python is found by registry and copied, never installed

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
