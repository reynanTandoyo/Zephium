<!-- dossier-format: 1 -->
# LES-005 · Parallel worktrees share one CARGO_TARGET_DIR (C:\Project\Zephium\target); a sep

- kind: lesson
- status: draft
- created: 2026-11-26T23:35:28+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: process,build-release
- history: 2026-11-26T23:35:28+01:00 reynan via reynan-claude: created

## Statement

Parallel worktrees share one CARGO_TARGET_DIR (C:\Project\Zephium\target); a separate target per checkout costs about 10 GB of disk.

## Valid for

This PC with several worktrees of the workspace

## Evidence

T-075 worker rules; T-074: removing the Zephium-baseline worktree freed about 10.2 GB
