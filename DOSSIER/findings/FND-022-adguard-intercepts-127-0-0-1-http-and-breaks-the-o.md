<!-- dossier-format: 1 -->
# FND-022 · AdGuard intercepts 127.0.0.1 HTTP and breaks the OAuth loopback tests

- kind: finding
- status: approved
- created: 2026-11-27T07:13:08+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-27T07:13:08+01:00 by reynan
- valid-from: 2026-11-27T07:13:08+01:00
- task: T-162
- topic: oauth,testing
- code: crates/zephium-oauth/src/loopback.rs
- history: 2026-11-27T07:13:08+01:00 reynan via reynan-claude: created
- history: 2026-11-27T07:13:08+01:00 reynan via reynan-claude: approved

## Observation

AdGuard (AdguardSvc.exe) on this PC intercepts plain HTTP on 127.0.0.1: it injects Permissions-Policy and CSP local.adguard.org headers or resets the connection (WSAECONNRESET 10054). This makes the zephium-oauth loopback tests fail (receives_the_code_after_ignoring_noise 5/5 runs, a_wrong_state_is_answered_400_and_the_sign_in_keeps_waiting 3/5); crates/zephium-oauth is unchanged since they passed in November. The real OAuth sign-in redirect to the loopback listener may be affected the same way.

## Evidence

w9-misc worker runs 2026-11-27 of cargo test -p zephium-oauth --locked (5 full runs)
