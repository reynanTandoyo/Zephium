<!-- dossier-format: 1 -->
# FND-371 · Cookie banners: DuckDuckGo autoconsent 19.6.0 (MPL-2.0, no network use found, 21

- kind: finding
- status: approved
- created: 2026-12-29T00:02:31+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T00:02:31+01:00 by reynan
- valid-from: 2026-12-29T00:02:31+01:00
- task: T-1467
- topic: security
- history: 2026-12-29T00:02:31+01:00 reynan via reynan-claude: created
- history: 2026-12-29T00:02:31+01:00 reynan via reynan-claude: approved

## Observation

Cookie banners: DuckDuckGo autoconsent 19.6.0 (MPL-2.0, no network use found, 2104 rules, about 1 MB) in a separate Edge with an empty profile, 27 websites. Banner gone without a click on 16: bbc, booking, chip, google, heise, mediamarkt, otto, spiegel, stackoverflow, theguardian, youtube, t-online, dhl, lidl, zalando, aldi-sued. It stayed on ikea and wetter.com. Odd: web.de showed a grey page with the rules, dhl did not scroll. No banner or test browser blocked: amazon, bahn, idealo, zeit, tagesschau, dm, kicker, reddit.

## Evidence

headless Edge, target/plan33/consent-probe.mjs, 2026-12-28
