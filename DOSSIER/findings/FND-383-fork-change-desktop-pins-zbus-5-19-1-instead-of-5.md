<!-- dossier-format: 1 -->
# FND-383 · Fork change: desktop pins zbus 5.19.1 instead of 5.17.0 (security notice)

- kind: finding
- status: approved
- created: 2026-12-29T11:29:20+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T11:29:20+01:00 by reynan
- valid-from: 2026-12-29T11:29:20+01:00
- task: T-1565
- topic: upstream-sync
- history: 2026-12-29T11:29:20+01:00 reynan via reynan-claude: created
- history: 2026-12-29T11:29:20+01:00 reynan via reynan-claude: approved

## Observation

desktop/Cargo.toml pins zbus twice; upstream/main has =5.17.0. At the next merge keep the higher version. cargo update changes many unrelated windows-sys lines in Cargo.lock; keep only the blocks of the updated packages and check with cargo metadata --locked.

## Evidence

RUSTSEC-2026-0724, cargo deny check of 2026-12-29 passes with 5.19.1.
