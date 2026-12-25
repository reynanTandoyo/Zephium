<!-- dossier-format: 1 -->
# FND-284 · Ad blocker lists stopped updating on 2026-12-04 because of the fork: OfficialSto

- kind: finding
- status: approved
- created: 2026-12-25T21:48:01+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T21:48:01+01:00 by reynan
- valid-from: 2026-12-25T21:48:01+01:00
- task: T-1195
- topic: security
- history: 2026-12-25T21:48:01+01:00 reynan via reynan-claude: created
- history: 2026-12-25T21:48:01+01:00 reynan via reynan-claude: approved

## Observation

Ad blocker lists stopped updating on 2026-12-04 because of the fork: OfficialStore::collect() refuses unknown names in blocker-official-v1, and the fork's extra lists (T-250 to T-257) are stored in its subfolder 'optional'. The update service refuses to start at every start and the built-in lists of 16 November are used. Read from code and folder dates, not yet proven by a test.

## Evidence

crates/zephium-blocker-update/src/official_store.rs:646-681; optional_lists.rs:111; service lib.rs:397; folder 'optional' written 2026-12-04 22:46, state.json last 22:01
