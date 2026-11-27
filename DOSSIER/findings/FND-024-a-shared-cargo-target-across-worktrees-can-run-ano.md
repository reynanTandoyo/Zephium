<!-- dossier-format: 1 -->
# FND-024 · A shared cargo target across worktrees can run another worktree code

- kind: finding
- status: approved
- created: 2026-11-27T09:15:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-27T09:15:47+01:00 by reynan
- valid-from: 2026-11-27T09:15:47+01:00
- topic: build-release,testing,process
- history: 2026-11-27T09:15:47+01:00 reynan via reynan-claude: created
- history: 2026-11-27T09:15:47+01:00 reynan via reynan-claude: approved

## Observation

Sharing one CARGO_TARGET_DIR between worktrees of this workspace lets cargo reuse an artifact built from another worktree: export_typescript_bindings run on main (C:\Project\Zephium) wrote a doc comment that exists only in the unmerged w12-invite-providers worktree. Cargo hashes path packages relative to the workspace root and checks freshness by file mtimes, so identical layouts collide and a newer build in another worktree looks fresh. Test, clippy and bindings results from parallel workers or the coordinator may therefore reflect another worktree. Main was re-verified with its own target folder C:\Project\Zephium\target-verify.

## Evidence

cargo test -p zephium-desktop export_typescript_bindings on main 2026-11-27 produced bindings.ts text found only in w12 (git grep on main: no match)
