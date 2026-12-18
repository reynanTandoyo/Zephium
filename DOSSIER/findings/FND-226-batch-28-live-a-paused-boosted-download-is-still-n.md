<!-- dossier-format: 1 -->
# FND-226 · Batch 28 live: a paused boosted download is still not kept at quit ('boost not k

- kind: finding
- status: approved
- created: 2026-12-18T09:58:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T09:58:26+01:00 by reynan
- valid-from: 2026-12-18T09:58:26+01:00
- task: T-1144
- tags: live-test,booster
- topic: modes
- history: 2026-12-18T09:58:26+01:00 reynan via reynan-claude: created
- history: 2026-12-18T09:58:26+01:00 reynan via reynan-claude: approved

## Observation

Batch 28 live: a paused boosted download is still not kept at quit ('boost not kept at quit', next start 'boost restore failed (missing_file)'); keeps_for_restart requires transfer.destination, which is never set for a live Windows download (only on the restore path)

## Evidence

target/plan28/s/c6*.jpg; diagnostics session 1797583584189-16308 and -25504; boost.rs keeps_for_restart, platform_windows.rs:785
