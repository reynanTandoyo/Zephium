<!-- dossier-format: 1 -->
# FND-232 · T-1135 failed live: Hetzner probe still declined (network) with a User-Agent

- kind: finding
- status: approved
- created: 2026-12-18T12:43:03+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T12:43:03+01:00 by reynan
- valid-from: 2026-12-18T12:43:03+01:00
- task: T-1152
- topic: modes
- history: 2026-12-18T12:43:03+01:00 reynan via reynan-claude: created
- history: 2026-12-18T12:43:03+01:00 reynan via reynan-claude: approved

## Observation

Batch 29 live: probe logs user_agent=true, then 'probe retried without page headers', then 'boost declined (network)'; native download takes over. The User-Agent theory is wrong; the decline line has no error kind.
