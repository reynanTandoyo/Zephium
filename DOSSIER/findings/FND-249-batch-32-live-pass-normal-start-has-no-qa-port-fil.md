<!-- dossier-format: 1 -->
# FND-249 · Batch 32 live: PASS normal start has no QA port file, no listening WebView2 port

- kind: finding
- status: approved
- created: 2026-12-19T00:48:23+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-19T00:48:23+01:00 by reynan
- valid-from: 2026-12-19T00:48:23+01:00
- task: T-1169
- topic: testing
- history: 2026-12-19T00:48:23+01:00 reynan via reynan-claude: created
- history: 2026-12-19T00:48:23+01:00 reynan via reynan-claude: approved

## Observation

Batch 32 live: PASS normal start has no QA port file, no listening WebView2 port, title 'Zephium', no qa line; PASS with --qa-control (started by scripts/fork/live/run.mjs) the log has 'qa: control on frame_port=.. page_port=..', qa-control.json has frame_port/page_port/pid, both ports listen on 127.0.0.1 only, /json/version answers 200, the window title is 'Zephium (QA control on)', and the file is gone after close; PASS the runner attaches, clicks radio:Mail and sees All inboxes in 1.7 s, lists page targets by title, checks the log, screenshots failures and closes Zephium, a 5-check run takes about 15 s. The sample checklist's guessed names fail (T-1169). T-1163 fail-fast phase-test ran: 6 steps, 715 s total with a per-step time table. T-1160 has unit tests only (Stop all needs the settings page, batch 33).

## Evidence

batch 32 live run on Zephium Custom 1.0.5 (build 1324c21d), 2026-12-19 00:43-00:52, reports in target/live-qa
