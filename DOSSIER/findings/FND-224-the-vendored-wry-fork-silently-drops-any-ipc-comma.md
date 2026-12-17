<!-- dossier-format: 1 -->
# FND-224 · The vendored wry fork silently drops any IPC command body over 64 KiB (CUSTOM_PR

- kind: finding
- status: approved
- created: 2026-12-17T14:07:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T14:07:14+01:00 by reynan
- valid-from: 2026-12-17T14:07:14+01:00
- task: T-1132
- topic: security
- history: 2026-12-17T14:07:14+01:00 reynan via reynan-claude: created
- history: 2026-12-17T14:07:14+01:00 reynan via reynan-claude: approved

## Observation

The vendored wry fork silently drops any IPC command body over 64 KiB (CUSTOM_PROTOCOL_BODY_LIMIT, IPC_PAYLOAD_LIMIT in vendor/wry/src/native_bounds.rs): the invoke never settles. This was the cause of the screenshot Save hang (T-1126/T-1132); any frame command sending more than 64 KiB hangs the same way

## Evidence

T-1132 worker read vendor/wry/src/native_bounds.rs:64 (64*1024) and :104; orchestrator confirmed by grep 2026-12-17; fix 59b4c306 sends the PNG in 32 KiB pieces
