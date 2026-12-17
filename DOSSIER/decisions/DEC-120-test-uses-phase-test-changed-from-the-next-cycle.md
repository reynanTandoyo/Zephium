<!-- dossier-format: 1 -->
# DEC-120 · TEST uses phase test-changed from the next cycle

- kind: decision
- status: approved
- created: 2026-12-17T00:34:06+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T00:34:06+01:00 by reynan
- valid-from: 2026-12-17T00:34:06+01:00
- topic: process
- history: 2026-12-17T00:34:06+01:00 reynan via reynan-claude: created
- history: 2026-12-17T00:34:06+01:00 reynan via reynan-claude: approved

## Decision

From the next phase cycle on, test_cmd in phase.toml becomes 'phase test-changed' (phase 0.5.0), replacing scripts/fork/phase-test.ps1, so TEST runs exactly the tests whose inputs changed since they last passed.

## Reason

reynan 2026-12-17: 'Ill approve everything. You can keep going.' after hearing phase 0.5.0 added test-changed; DEC-068 wants only touched tests, and our own script missed the cycle's work once phase land began pushing each task.
