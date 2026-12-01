<!-- dossier-format: 1 -->
# FND-027 · Environment-only test failures on this PC (blocker ACL location, symlink privilege, flaky image test)

- kind: finding
- status: approved
- created: 2026-11-27T19:37:25+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-27T19:37:25+01:00 by reynan
- valid-from: 2026-11-27T19:37:25+01:00
- task: T-167
- topic: testing
- tags: tests,windows,baseline,acl
- refines: FND-003
- distinct: FND-002, FND-024, FND-001
- related: FND-022
- history: 2026-11-27T19:37:25+01:00 reynan via reynan-claude: created
- history: 2026-11-27T19:37:25+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — refines FND-003
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-002
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-022
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-024
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-001

## Observation

On this PC some upstream tests fail for environmental reasons, not code: (1) zephium-blocker cache/worker tests (about 20) create temp dirs in the crate folder and call SetFileSecurityW to change the owner; this is refused under C:\Project\Zephium but works in worktrees under C:\Users\reyna (the crate is identical to upstream a99a6411a and passes there); (2) zephium-private-fs fixed_database_refuses_real_reparse_without_touching_target needs the symlink privilege (Os error 1314) and fails on pure upstream too; (3) SemanticMedia component test "a larger observed image is sanitized..." is timing-flaky on pure upstream.

## Evidence

Final check of main 2026-11-27; baseline worker run on upstream 6a96cee01 (blocker 186/186 pass, private-fs 1 fail Os 1314, SemanticMedia 1 fail); cargo test -p zephium-blocker on main still fails at cache.rs:1940
