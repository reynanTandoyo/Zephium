<!-- dossier-format: 1 -->
# FND-271 · Fork change: tests read the messages as one module

- kind: finding
- status: approved
- created: 2026-12-25T11:38:49+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T11:38:49+01:00 by reynan
- valid-from: 2026-12-25T11:38:49+01:00
- task: T-1188
- topic: upstream-sync
- history: 2026-12-25T11:38:49+01:00 reynan via reynan-claude: created
- history: 2026-12-25T11:38:49+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: frame/vitest-messages.ts, frame/vitest-messages.test.ts. Upstream file edited: frame/vitest.config.ts (one import, bundledMessages() before i18nLocales() in both projects). On an upstream change of i18n-locales.ts or the Paraglide output, vitest-messages.test.ts fails first.
