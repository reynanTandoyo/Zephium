<!-- dossier-format: 1 -->
# FND-409 · A test-only helper above the code hides tools from the catalog test

- kind: finding
- status: approved
- created: 2027-01-02T03:30:49+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T03:30:49+01:00 by reynan
- valid-from: 2027-01-02T03:30:49+01:00
- task: T-1585
- topic: testing
- history: 2027-01-02T03:30:49+01:00 reynan via reynan-claude: created
- history: 2027-01-02T03:30:49+01:00 reynan via reynan-claude: approved

## Observation

mcp_server/catalog.rs tests read the adapter files as text up to the first cfg(test) mark. A cfg(test) function in the middle of mail_read.rs made every tool declared below it look undeclared. Test-only helpers of an assist_tools file belong in its tests module at the end.

## Evidence

phase run test 1 of cycle-20270101T232059Z, mcp_server::catalog::tests; commit 88691c65
