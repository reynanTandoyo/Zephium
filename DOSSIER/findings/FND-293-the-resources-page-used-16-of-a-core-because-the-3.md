<!-- dossier-format: 1 -->
# FND-293 · The Resources page used 16% of a core because the 30 bars of the memory chart gl

- kind: finding
- status: approved
- created: 2026-12-26T03:18:01+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T03:18:01+01:00 by reynan
- valid-from: 2026-12-26T03:18:01+01:00
- task: T-1234
- topic: modes
- history: 2026-12-26T03:18:01+01:00 reynan via reynan-claude: created
- history: 2026-12-26T03:18:01+01:00 reynan via reynan-claude: approved

## Observation

The Resources page used 16% of a core because the 30 bars of the memory chart glided after every sample (376 style passes in 10 s); reading the graphics counters costs only 4 ms per sample

## Evidence

Per-process processor time and Performance.getMetrics on the installed app, 2026-12-26
