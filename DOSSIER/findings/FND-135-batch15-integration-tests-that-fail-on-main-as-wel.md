<!-- dossier-format: 1 -->
# FND-135 · Batch15 integration: tests that fail on main as well

- kind: finding
- status: approved
- created: 2026-12-11T11:56:21+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T11:56:21+01:00 by reynan
- valid-from: 2026-12-11T11:56:21+01:00
- topic: testing
- history: 2026-12-11T11:56:21+01:00 reynan via reynan-claude: created
- history: 2026-12-11T11:56:21+01:00 reynan via reynan-claude: approved

## Observation

Four failures are not from batch15 and also occur on main: zephium-app work_models::tests::defaults_choices_failures_and_stale_results_stay_truthful (stack overflow in debug, T-755); zephium-engine content_filter synchronous_request_callback_never_defers_or_dispatches (try_with in the callback, T-756); 6 Work ModelPicker component tests with two 'Effort: ...' buttons (T-757); and the zephium-app onboarding test that times out under a parallel run but passes alone (T-759).

## Evidence

Windows 11 host, fix/batch15 at 7fd19cd68; main checked in a temporary worktree at 8c46f20c2.
