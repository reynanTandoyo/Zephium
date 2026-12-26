<!-- dossier-format: 1 -->
# LES-022 · Parallel worker briefs must forbid running tests, clippy, builds and frame check

- kind: lesson
- status: approved
- created: 2026-12-14T22:33:45+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- topic: process
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-14T22:33:45+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

Parallel worker briefs must forbid running tests, clippy, builds and frame checks: workers write code and test files, format, commit and report; the coordinator compiles and tests once after merging all branches (DEC-068 rule 2, DEC-098)

## Valid for

all multi-worker batches

## Evidence

2026-12-14 batches 21-23: briefs told 9 workers to test their own work; they queued on the shared cargo target for hours and reynan had to repeat the rule
