<!-- dossier-format: 1 -->
# FND-060 · Fork change: Fork database track (T-054)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-054
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Fork database track (T-054)

`crates/zephium-store/src/fork_migrations.rs` (`FORK_META` v1–v7, pinned fingerprints, two-phase `convert_legacy_meta_if_needed` for legacy fork META v29–v32 profiles into `fork.sqlite` with post-conversion downgrade protection). **Rule:** new fork tables get a new `FORK_META` version, never a `META` version, and shipped fork steps are never renumbered; upstream `META` (now v29 `work_composer_drafts`, `1606e7987`) is taken unchanged. Minimal edits to upstream files in `crates/zephium-store/src/`: `lib.rs` (`mod fork_migrations;`), `migrations.rs` (`FORK_META` family in `expected_manifest`, `pub(crate)` `SchemaObject` and `schema_manifest`; `META` stays identical to upstream v0–v29), `hub/filesystem.rs` (`open_fork_database`, `pub(crate)` open/config helpers), `hub/mod.rs` (`fork: Connection`, `convert_legacy_meta_if_needed` call, `open_fork_database` + `FORK_META` + `mark_authoritative`, `pub(crate) mod filesystem;`), `actor.rs` (`mod mail;`, `mod calendar;`, `Cmd::Mail`, `Cmd::Calendar`)

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
