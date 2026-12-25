<!-- dossier-format: 1 -->
# FND-276 · The installer build keeps mostly one core busy: the release profile sets codegen

- kind: finding
- status: approved
- created: 2026-12-25T17:15:06+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T17:15:06+01:00 by reynan
- valid-from: 2026-12-25T17:15:06+01:00
- task: T-1191
- topic: build-release
- history: 2026-12-25T17:15:06+01:00 reynan via reynan-claude: created
- history: 2026-12-25T17:15:06+01:00 reynan via reynan-claude: approved

## Observation

The installer build keeps mostly one core busy: the release profile sets codegen-units = 1 (upstream's choice), so each big crate compiles as one unit, one after another

## Evidence

Compile time 12m03s of the 13m28s build on 2026-12-25; batch 36, where only zephium-desktop was recompiled, still took 10m43s. Computer: 8 cores, 16 threads, 31 GB.
