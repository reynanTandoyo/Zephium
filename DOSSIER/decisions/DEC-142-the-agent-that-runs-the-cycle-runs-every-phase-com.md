<!-- dossier-format: 1 -->
# DEC-142 · The agent that runs the cycle runs every phase command itself, with a reason: wh

- kind: decision
- status: approved
- created: 2026-12-27T17:48:39+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-27T17:48:39+01:00 by reynan
- valid-from: 2026-12-27T17:48:39+01:00
- task: T-1295
- standing: yes
- topic: process
- history: 2026-12-27T17:48:39+01:00 reynan via reynan-claude: created
- history: 2026-12-27T17:48:39+01:00 reynan via reynan-claude: approved

## Decision

The agent that runs the cycle runs every phase command itself, with a reason: when phase.toml has to change, it changes it between cycles, runs phase config accept and tells reynan what changed

## Reason

phase 2.3.0 has no owner-only commands any more; reynan does not want to run them by hand
