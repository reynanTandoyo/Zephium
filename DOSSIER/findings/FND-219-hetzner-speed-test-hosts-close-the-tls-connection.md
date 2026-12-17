<!-- dossier-format: 1 -->
# FND-219 · Hetzner speed-test hosts close the TLS connection for reqwest+rustls, so the boo

- kind: finding
- status: approved
- created: 2026-12-17T13:34:03+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T13:34:03+01:00 by reynan
- valid-from: 2026-12-17T13:34:03+01:00
- task: T-1135
- topic: modes
- history: 2026-12-17T13:34:03+01:00 reynan via reynan-claude: created
- history: 2026-12-17T13:34:03+01:00 reynan via reynan-claude: approved

## Observation

Hetzner speed-test hosts close the TLS connection for reqwest+rustls, so the booster declines (network) and falls back to a normal download

## Evidence

Live check 2026-12-17: ash-speed.hetzner.com 100MB.bin logged 'boost declined (network)'; curl and WebView2 fetch the same file; fallback hash identical; probe in target/plan27/probe
