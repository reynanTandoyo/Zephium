<!-- dossier-format: 1 -->
# LES-006 · After merging branches, regenerate frame/src/shared/ipc/bindings.ts with cargo t

- kind: lesson
- status: draft
- created: 2026-11-26T23:35:28+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- topic: process,upstream-sync
- code: frame/src/shared/ipc/bindings.ts
- history: 2026-11-26T23:35:28+01:00 reynan via reynan-claude: created

## Statement

After merging branches, regenerate frame/src/shared/ipc/bindings.ts with cargo test -p zephium-desktop --locked export_typescript_bindings instead of hand-merging it.

## Valid for

Any merge that touches IPC types or commands

## Evidence

T-075 batch setup; AGENTS.md generated-files rule; upstream-merge-report.md section 2
