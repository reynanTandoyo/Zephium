<!-- dossier-format: 1 -->
# DEC-094 · Take a hand-picked set of official upstream fixes (T-844, 86 of 298 commits) int

- kind: decision
- status: approved
- created: 2026-12-13T23:16:36+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T23:16:36+01:00 by reynan
- valid-from: 2026-12-13T23:16:36+01:00
- task: T-844
- topic: upstream-sync
- supersedes: DEC-070
- history: 2026-12-13T23:16:36+01:00 reynan via reynan-claude: created
- history: 2026-12-13T23:16:36+01:00 reynan via reynan-claude: approved

## Decision

Take a hand-picked set of official upstream fixes (T-844, 86 of 298 commits) into the fork by cherry-pick; no full upstream merge

## Reason

reynan 2026-12-13: "yes include the official fixes, go ahead" after the commit-by-commit review; picks are Windows-relevant fixes, security pins and clean small fixes; conflicting low-value commits stay out.

## Rejected

Full merge of upstream/main (45 conflicting files, little visible gain).
