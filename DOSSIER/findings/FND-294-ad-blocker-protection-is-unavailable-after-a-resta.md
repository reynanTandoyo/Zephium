<!-- dossier-format: 1 -->
# FND-294 · Ad blocker protection is unavailable after a restart: failure compile_resource_l

- kind: finding
- status: approved
- created: 2026-12-26T05:30:51+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T05:30:51+01:00 by reynan
- valid-from: 2026-12-26T05:30:51+01:00
- task: T-1235
- topic: security
- history: 2026-12-26T05:30:51+01:00 reynan via reynan-claude: created
- history: 2026-12-26T05:30:51+01:00 reynan via reynan-claude: approved

## Observation

Ad blocker protection is unavailable after a restart: failure compile_resource_limit, about 107,000 element-hiding lines against a limit of 50,000 with all optional lists on; no ads are blocked

## Evidence

blocker_status on the installed app 90 s after three starts; lines counted in the stored lists, 2026-12-26
