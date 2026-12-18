<!-- dossier-format: 1 -->
# FND-236 · Hetzner closes TLS for a browser User-Agent without a same-host referer

- kind: finding
- status: approved
- created: 2026-12-18T13:13:19+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T13:13:19+01:00 by reynan
- valid-from: 2026-12-18T13:13:19+01:00
- task: T-1152
- topic: modes
- history: 2026-12-18T13:13:19+01:00 reynan via reynan-claude: created
- history: 2026-12-18T13:13:19+01:00 reynan via reynan-claude: approved

## Observation

Probe with reqwest 0.13.4 (T-1152): ash-speed.hetzner.com drops the TLS connection for any browser User-Agent (Mozilla, Chrome, Edge, Firefox) sent without a same-host referer; the booster fallback UA, a curl UA, or a browser UA plus a same-host referer get 206. The T-1146 bare retry kept the page UA and failed too; the bare retry now drops the UA as well (73fbde50). The T-1135 'no UA' theory was wrong.
