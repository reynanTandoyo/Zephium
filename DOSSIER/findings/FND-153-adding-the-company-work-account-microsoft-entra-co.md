<!-- dossier-format: 1 -->
# FND-153 · Adding the company work account (Microsoft Entra, company Microsoft 365 tenant)

- kind: finding
- status: approved
- created: 2026-12-12T21:57:23+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T21:57:23+01:00 by reynan
- valid-from: 2026-12-12T21:57:23+01:00
- topic: oauth
- history: 2026-12-12T21:57:23+01:00 reynan via reynan-claude: created
- history: 2026-12-12T21:57:23+01:00 reynan via reynan-claude: approved

## Observation

Adding the company work account (Microsoft Entra, company Microsoft 365 tenant) to Zephium through Microsoft sign-in stops at 'Need admin approval': the tenant requires an admin to consent to third-party apps, so the Teams calendar cannot be read until IT approves Zephium's client ID or a tenant-registered client ID is used

## Evidence

reynan, live attempt in installed Zephium Custom batch17, 2026-12-12
