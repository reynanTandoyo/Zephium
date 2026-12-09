<!-- dossier-format: 1 -->
# HOW-003 · Regenerate the IPC bindings

- kind: howto
- status: approved
- created: 2026-11-26T23:36:13+01:00
- author: reynan
- via: reynan-claude
- software: cargo
- topic: process
- tags: bindings,ipc
- related: LES-006
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-26T23:36:13+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related LES-006
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Purpose

Update frame/src/shared/ipc/bindings.ts, work-constants.ts and theme-presets.json after Rust IPC types change or after a merge.

## Steps

1. cargo test -p zephium-desktop --locked export_typescript_bindings. 2. Review all three generated files. 3. Run pnpm --dir frame run check.

## Traps

Never hand-edit or hand-merge the generated files.
