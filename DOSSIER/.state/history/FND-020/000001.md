<!-- dossier-format: 1 -->
# FND-020 · Fork DB conversion v1 was not crash-safe across two WAL files

- kind: finding
- status: approved
- created: 2026-11-27T06:36:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-27T06:36:16+01:00 by reynan
- valid-from: 2026-11-27T06:36:16+01:00
- task: T-139
- topic: database
- code: crates/zephium-store/src/fork_migrations.rs
- history: 2026-11-27T06:36:16+01:00 reynan via reynan-claude: created
- history: 2026-11-27T06:36:16+01:00 reynan via reynan-claude: approved

## Observation

The first version of the fork database conversion (branch reynanTandoyo/w1-db-track, c516ff1e3) copied rows into an ATTACHed fork.sqlite and dropped them from meta in one transaction. Both files are in WAL mode, where SQLite keeps a multi-file transaction atomic only per file, so a crash during commit could leave meta converted and fork.sqlite empty: all mail and calendar accounts and data lost. Not merged; sent back for a two-phase copy-then-drop design with a fault-injection test.

## Evidence

Independent review 2026-11-27 (source reading of fork_migrations.rs ~109-137 and sqlite3.c vdbeCommit); https://www.sqlite.org/lang_attach.html
