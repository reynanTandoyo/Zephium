<!-- dossier-format: 1 -->
# LES-005 · Parallel worktrees share one CARGO_TARGET_DIR (C:\Project\Zephium\target); a sep

- kind: lesson
- status: approved
- created: 2026-11-26T23:35:28+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: process,build-release
- tags: cargo-target,worktree,disk
- related: FND-024
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-26T23:35:28+01:00 reynan via reynan-claude: created
- history: 2026-11-27T09:15:47+01:00 reynan via reynan-claude: changed — updated
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-024
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Statement

Give each worktree its own CARGO_TARGET_DIR (about 10 GB each; this PC has room). A shared target lets cargo reuse artifacts built from another worktree, so tests, clippy and generated bindings can silently reflect the wrong code.

## Valid for

Several worktrees of this workspace building at the same time on this PC

## Evidence

FND on 2026-11-27: bindings regenerated on main contained w12-only text; earlier T-074 freed about 10.2 GB per extra target
