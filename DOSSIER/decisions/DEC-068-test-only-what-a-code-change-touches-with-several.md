<!-- dossier-format: 1 -->
# DEC-068 · Test only what a code change touches; with several todo items or agents, write a

- kind: decision
- status: approved
- created: 2026-12-11T08:07:25+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:07:25+01:00 by reynan
- valid-from: 2026-12-11T08:07:25+01:00
- topic: process
- history: 2026-12-11T08:07:25+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:07:25+01:00 reynan via reynan-claude: approved

## Decision

Test only what a code change touches; with several todo items or agents, write all code changes first and test once at the end; on failures list them all, fix all, then rerun only the failed tests

## Reason

Full workspace and full component-suite runs took hours on this machine and did not test anything the change could affect beyond the targeted runs (reynan, 2026-12-11).

## Rejected

Run the whole Rust workspace and all 395 component test files before every installer build.
