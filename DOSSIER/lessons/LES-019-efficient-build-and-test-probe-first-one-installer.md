<!-- dossier-format: 1 -->
# LES-019 · Efficient build and test: probe first, one installer per batch, one live QA pass

- kind: lesson
- status: approved
- created: 2026-12-13T20:21:23+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T20:21:23+01:00 by reynan
- valid-from: 2026-12-13T20:21:23+01:00
- confidence: experience
- check: CLAUDE.md section 6 'Efficient build and test' and agent memory efficient-build-and-test
- check-state: owed
- topic: process
- history: 2026-12-13T20:21:23+01:00 reynan via reynan-claude: created
- history: 2026-12-13T20:21:23+01:00 reynan via reynan-claude: approved

## Statement

Efficient build and test rule (reynan, 2026-12-13). 1) Prove the core idea first: before any large change, run a probe of at most 10 minutes against the real engine, API or app; write no big code and start no helper agent until it passes, and put the probe result in the helper's prompt. 2) Check disk space before every build (Get-PSDrive C); below 50 GB free, delete target\debug and the target folders inside .claude\worktrees. 3) One installer per batch: write all fixes first, run only the targeted checks (fmt, clippy for changed crates, tests of changed code), then build the installer once. 4) Every new native path writes one diagnostics line per outcome (never URLs or secrets), so one live try shows where it fails. 5) Never wait idle: while a build runs, review, write notes, prepare the live checklist or code the next fix. 6) Live QA in one pass from a written checklist: install, check the PC is unlocked (foreground window) before keyboard tests, then run every check of the batch. 7) On failure, read the log, fix every cause found, rebuild once. 8) If the same live check fails twice for the same reason, stop and report in plain words instead of looping. 9) Report briefly, only at real milestones.

## Valid for

All code and QA work on this fork by any agent, on reynan's Windows machine

## Evidence

Session 2026-12-10..13: a 4,000-line PDF reader was built on an untested idea (GetContent returns a 360-byte viewer placeholder), costing several 20-30 min installer builds; the disk filled to 0.1 GB (target\debug 205 GB) and broke a build; reynan's complaint 2026-12-13
