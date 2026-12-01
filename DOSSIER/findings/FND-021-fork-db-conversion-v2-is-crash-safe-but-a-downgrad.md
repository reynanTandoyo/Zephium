<!-- dossier-format: 1 -->
# FND-021 · Fork DB conversion v2 is crash-safe but a downgrade could wipe fork.sqlite

- kind: finding
- status: approved
- created: 2026-11-27T06:49:15+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-27T06:49:15+01:00 by reynan
- valid-from: 2026-11-27T06:49:15+01:00
- task: T-139
- topic: database
- code: crates/zephium-store/src/fork_migrations.rs
- tags: fork-sqlite,downgrade,crash-safety,review
- refines: FND-020
- related: DEC-006
- history: 2026-11-27T06:49:15+01:00 reynan via reynan-claude: created
- history: 2026-11-27T06:49:15+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — refines FND-020
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-006

## Observation

Second review of the two-phase fork DB conversion (e19bc114a, 7937c247e): every crash point on the normal upgrade path converges without data loss, but downgrading to an older fork build (which recreates the legacy tables empty) and upgrading again would wipe fork.sqlite. Sent back: a completed-conversion marker in fork.sqlite; with the marker set, empty legacy tables are only dropped and non-empty ones make the open refuse with a clear error, never delete.

## Evidence

Independent review 2026-11-27 (fork_migrations.rs ~248-259, main migrations.rs META v29-v32); zephium-store fork tests 14/14
