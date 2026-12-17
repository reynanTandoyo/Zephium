<!-- dossier-format: 1 -->
# FND-210 · Download booster probe: public test servers cap parallel connections per IP (HTT

- kind: finding
- status: approved
- created: 2026-12-17T06:48:43+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T06:48:43+01:00 by reynan
- valid-from: 2026-12-17T06:48:43+01:00
- task: T-1002
- topic: modes
- history: 2026-12-17T06:48:43+01:00 reynan via reynan-claude: created
- history: 2026-12-17T06:48:43+01:00 reynan via reynan-claude: approved

## Observation

Download booster probe: public test servers cap parallel connections per IP (HTTP 429 beyond 2), so 8 ranges gave only a 1.0-1.15x gain; the booster must lower its connection count on 429/503 or fall back to one stream

## Evidence

T-1002 probe 2026-12-17: two range-capable public test hosts, single 4.4-12.2 MB/s, 2 ranges 5.08 vs 4.41/5.01 MB/s, 8 ranges only 2 of 8 parts finished, one host then blocked the IP
