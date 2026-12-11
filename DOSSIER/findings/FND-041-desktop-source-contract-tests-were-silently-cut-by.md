<!-- dossier-format: 1 -->
# FND-041 · Desktop source-contract tests were silently cut by an early #[cfg(test)]

- kind: finding
- status: approved
- created: 2026-12-11T05:55:32+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T05:55:32+01:00 by reynan
- valid-from: 2026-12-11T05:55:32+01:00
- task: T-714
- topic: testing
- code: desktop/src/lib.rs::write_diagnostic_to, desktop/src/assist_tools/sandbox.rs
- history: 2026-12-11T05:55:32+01:00 reynan via reynan-claude: created
- history: 2026-12-11T05:55:32+01:00 reynan via reynan-claude: approved

## Observation

desktop lib tests failed 9 of 745 on Windows: a #[cfg(test)] helper (write_diagnostic_to, added 2026-12-04) above the tests cut the source-contract tests that read lib.rs only up to the first #[cfg(test)]; and a_missing_sandbox_is_unavailable read the global sandbox that the_delete_hook test sets, so it failed by test order. Fixed in T-714's commit: helper moved into mod tests, sandbox test uses its own absent runner. Also MailTooltips Move test picked the Snooze trigger (shared class mail-move since T-711); selector narrowed.

## Evidence

cargo test -p zephium-desktop --locked: 736 passed 9 failed before, 745 passed after
