<!-- dossier-format: 1 -->
# FND-378 · Fork change: the blocker fork check knows the test-only self dependencies and our list limit

- kind: finding
- status: approved
- created: 2026-12-29T08:31:13+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T08:31:13+01:00 by reynan
- valid-from: 2026-12-29T08:31:13+01:00
- task: T-1499
- topic: upstream-sync
- history: 2026-12-29T08:31:13+01:00 reynan via reynan-claude: created
- history: 2026-12-29T08:31:13+01:00 reynan via reynan-claude: approved

## Observation

xtask/src/adblock_provenance.rs (upstream file) accepts one more dev-dependency in zephium-blocker-update and zephium-blocker-service: the crate itself, path ".", feature official-https, nothing else (require_self_dev_dependency, with a test). It exists since T-1295 so phase can test each crate alone. assets/blocker-seed/v1/compile-report.json records max_rules 300000 (ours since bca1589be) and the measured scriptlet_program_bytes. On an upstream merge keep both edits; after any scriptlet change write the new measured scriptlet_program_bytes, as upstream does.

## Evidence

check-blocker-security-fork passed in full on Windows on 2026-12-29, run from a copy of xtask.exe; started through cargo it fails with os error 5 because it rebuilds the running program.
