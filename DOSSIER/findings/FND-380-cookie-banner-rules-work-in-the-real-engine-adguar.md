<!-- dossier-format: 1 -->
# FND-380 · Cookie banner rules work in the real engine; AdGuard for Windows also changes pages inside WebView2 programs

- kind: finding
- status: approved
- created: 2026-12-29T09:46:31+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T09:46:31+01:00 by reynan
- valid-from: 2026-12-29T09:46:31+01:00
- task: T-1483
- topic: modes
- history: 2026-12-29T09:46:31+01:00 reynan via reynan-claude: created
- history: 2026-12-29T09:46:31+01:00 reynan via reynan-claude: approved

## Observation

Probe of 2026-12-29 in WebView2 with an empty profile: the rule set of DuckDuckGo (autoconsent 19.6.0) run after the page has loaded clears the banner on 15 of 21 tried websites, in the page and in frames, without pressing accept. web.de and gmx.net show their accept-or-pay wall as a page of its own over a blurred picture, so hiding it helps nobody. AdGuard for Windows injects its own style into pages of WebView2 programs on this PC and hides banners there; a look at a page in the installed app does not prove that Zephium did it.
