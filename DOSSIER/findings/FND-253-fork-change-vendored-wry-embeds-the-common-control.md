<!-- dossier-format: 1 -->
# FND-253 · Fork change: vendored wry embeds the Common Controls v6 manifest in its own test program (T-1159)

- kind: finding
- status: approved
- created: 2026-12-24T18:05:09+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T18:05:09+01:00 by reynan
- valid-from: 2026-12-24T18:05:09+01:00
- task: T-1159
- topic: upstream-sync
- history: 2026-12-24T18:05:09+01:00 reynan via reynan-claude: created
- history: 2026-12-24T18:05:09+01:00 reynan via reynan-claude: approved

## Observation

vendor/wry/build.rs passes a manifest link argument on Windows MSVC so that wry's own lib tests start (they ended with STATUS_ENTRYPOINT_NOT_FOUND). It affects only wry's own link targets, not Zephium. Noted in vendor/wry/FORK.toml and UPSTREAM.md. On a wry rebase keep the block or drop it if upstream embeds a manifest itself.
