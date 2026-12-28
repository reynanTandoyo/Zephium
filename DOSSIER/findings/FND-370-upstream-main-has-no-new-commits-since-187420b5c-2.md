<!-- dossier-format: 1 -->
# FND-370 · upstream/main has no new commits since 187420b5c (2026-12-24). upstream/next (77

- kind: finding
- status: approved
- created: 2026-12-28T23:50:33+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T23:50:33+01:00 by reynan
- valid-from: 2026-12-28T23:50:33+01:00
- task: T-1472
- topic: upstream-sync
- history: 2026-12-28T23:50:33+01:00 reynan via reynan-claude: created
- history: 2026-12-28T23:50:33+01:00 reynan via reynan-claude: approved

## Observation

upstream/main has no new commits since 187420b5c (2026-12-24). upstream/next (77741dbd7, 1,277 non-merge commits beyond main) was reviewed for single fixes: 221 touch shared code, about 50 are worth taking, 36 apply cleanly in order. Next review starts after 77741dbd7

## Evidence

Read-only on 2026-12-28: git fetch, path filter, three Sonnet helpers, git apply --cached in a temporary index; nothing built or tested
