<!-- dossier-format: 1 -->
# FND-235 · Fork change: vendored wry answers an over-limit IPC request with a CORS-readable 413 (T-1149)

- kind: finding
- status: approved
- created: 2026-12-18T13:02:57+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T13:02:57+01:00 by reynan
- valid-from: 2026-12-18T13:02:57+01:00
- task: T-1149
- topic: upstream-sync
- code: vendor/wry/src/webview2/mod.rs
- history: 2026-12-18T13:02:57+01:00 reynan via reynan-claude: created
- history: 2026-12-18T13:02:57+01:00 reynan via reynan-claude: approved

## Observation

vendor/wry/src/webview2/mod.rs (custom protocol handler, inside the existing 'bounded native input and primitive evaluation contracts' patch set of vendor/wry/FORK.toml): a request refused by a native size bound (body over 64 KiB, oversized header or method) now gets 413 with Access-Control-Allow-Origin * and a fixed text/plain reason, so the invoke rejects through its error callback. Before, the bare 400 lacked CORS, the fetch rejected, Tauri switched to postMessage for good and dropped the oversized message silently (FND-224). Two unit tests in the same file. Merge note: keep this when rebasing wry; the postMessage path still drops over-64 KiB messages if Tauri falls back for another reason.
