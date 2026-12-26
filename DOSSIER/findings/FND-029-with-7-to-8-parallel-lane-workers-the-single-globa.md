<!-- dossier-format: 1 -->
# FND-029 · With 7 to 8 parallel lane workers, the single global heavy-command lock (C:\Proj

- kind: finding
- status: approved
- created: 2026-12-06T21:13:46+01:00
- author: reynan
- via: reynan-claude
- tags: inbox
- topic: process
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-06T21:13:46+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Observation

With 7 to 8 parallel lane workers, the single global heavy-command lock (C:\Project\with-heavy-lock.ps1, one named mutex) serializes every vitest, cargo, vite build and frame check. Lanes spend most of their time queued: after about 90 minutes only 6 tasks were done. File conflicts are not the issue (each lane has its own worktree); the lock protects CPU and RAM after earlier crashes from parallel Chromium and cargo runs. Idea to fix: a counting lock, one slot for Chromium component runs and vite build, two slots for cargo clippy/test, unit-only vitest and frame check; watch free RAM (PC has 16 cores, 31 GB, about 12 GB free at the time) and fall back to the single lock if it drops below about 4 GB. Also todo done verify times out at 300 s in the queue, so workers close with --no-verify --force.

## Evidence

Session 2026-12-06: git commit counts per lane worktree, todo summary 392 to 398 done, Get-CimInstance resources; earlier PC crash from full test:component
