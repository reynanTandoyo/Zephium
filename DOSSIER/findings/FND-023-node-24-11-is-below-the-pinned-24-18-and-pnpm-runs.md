<!-- dossier-format: 1 -->
# FND-023 · Node 24.11 is below the pinned 24.18 and pnpm runs only through corepack here

- kind: finding
- status: approved
- created: 2026-11-27T07:48:12+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-27T07:48:12+01:00 by reynan
- valid-from: 2026-11-27T07:48:12+01:00
- topic: build-release,testing
- tags: node,pnpm,corepack,toolchain
- distinct: FND-024
- history: 2026-11-27T07:48:12+01:00 reynan via reynan-claude: created
- history: 2026-11-27T07:48:12+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-024

## Observation

On this PC Node is v24.11.0, below the pinned 24.18.x (frame engines field warns on pnpm install), and pnpm is not on PATH outside Orca worker shells: it runs through corepack (corepack pnpm; the frame check script calls pnpm itself, so a corepack shim directory on PATH is needed). An interrupted frame check can leave frame/src/shared/i18n/messages.d.ts empty, which makes svelte-check report 373 "is not a module" errors until pnpm run i18n is rerun.

## Evidence

node --version; corepack pnpm install --frozen-lockfile warning; frame check runs on main 2026-11-27
