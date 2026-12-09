<!-- dossier-format: 1 -->
# LES-003 · Keep a baseline checkout at the commit before a batch to tell pre-existing test

- kind: lesson
- status: approved
- created: 2026-11-26T23:35:27+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- topic: testing,process
- tags: tests,baseline,worktree
- related: FND-003
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-003
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Statement

Keep a baseline checkout at the commit before a batch to tell pre-existing test failures from new ones before blaming a change.

## Valid for

Batches that touch crates with known failing Windows tests (zephium-app, frame component tests)

## Evidence

T-075 and T-0007: 10 zephium-app tests and T-067 component tests failed identically on baseline 0564fa74a
