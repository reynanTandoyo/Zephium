<!-- dossier-format: 1 -->
# FND-384 · Fork change: ten more scriptlets and rules for all countries of a site (T-1501 to T-1503)

- kind: finding
- status: approved
- created: 2026-12-29T12:33:10+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T12:33:10+01:00 by reynan
- valid-from: 2026-12-29T12:33:10+01:00
- task: T-1503
- topic: upstream-sync
- history: 2026-12-29T12:33:10+01:00 reynan via reynan-claude: created
- history: 2026-12-29T12:33:10+01:00 reynan via reynan-claude: approved

## Observation

Taken from upstream/next: bb54d3a37 (ten scriptlets; coverage.rs counts scriptlet rules only, as psl, the lab site list and procedural cosmetics were not here) and 4fbcae569 (entity rules such as google.*, psl =2.1.220, CACHE_FORMAT_VERSION 5 to 6, so stored lists are made anew; POLICY_FORMAT_VERSION stays 9). compile-report.json made anew from the same list files, docs/adblock.md extended. Scriptlet calls 1138 to 4588, static hiding rules 30080 to 31309, unknown scriptlet rules 8588 to 1439. T-1500 (helper process of upstream) is not taken yet, its need is measured first.

## Evidence

Commits c658f7c8f, 74bc59b8c, 24b3cea2e on main, 2026-12-29.
