<!-- dossier-format: 1 -->
# FND-248 · Fork change: --qa-control start flag for live QA (T-1161)

- kind: finding
- status: approved
- created: 2026-12-19T00:05:28+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-19T00:05:28+01:00 by reynan
- valid-from: 2026-12-19T00:05:28+01:00
- task: T-1161
- topic: upstream-sync
- history: 2026-12-19T00:05:28+01:00 reynan via reynan-claude: created
- history: 2026-12-19T00:05:28+01:00 reynan via reynan-claude: approved
- history: 2026-12-24T16:05:31+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Fork-only file desktop/src/qa_control.rs (Windows only): parses --qa-control, picks two loopback ports, writes <profile>/qa-control.json {frame_port,page_port,pid} and deletes it at exit, sets the main window title 'Zephium (QA control on)', logs 'qa: control on'. Edits to upstream files, kept minimal: desktop/src/lib.rs, float_card.rs, mail_window.rs, mini.rs take the privileged args from qa_control (the const PRIVILEGED_WEBVIEW2_BROWSER_ARGS is unchanged and is the value without the flag); crates/zephium-engine/src/network.rs gains set_qa_debug_port and browser_arguments() appends the QA page port; crates/zephium-engine/src/lib.rs re-exports it. The upstream WebView2 environment-override refusal (webview2.rs, platform/windows.rs) is unchanged (DEC-124, FND-243). Merge note: if upstream changes browser_arguments() or the privileged args const, keep both. Since T-1168 (batch 33) private windows use private_browser_arguments() without the QA port, chosen in host/construction.rs (build_view_inner, ensure_windows_profile_environment_impl).
