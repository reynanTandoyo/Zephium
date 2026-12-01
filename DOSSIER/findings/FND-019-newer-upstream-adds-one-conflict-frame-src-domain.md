<!-- dossier-format: 1 -->
# FND-019 · Newer upstream adds one conflict: frame/src/domain/voice/settings.svelte.ts

- kind: finding
- status: approved
- created: 2026-11-27T06:25:00+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-27T06:25:00+01:00 by reynan
- valid-from: 2026-11-27T06:25:00+01:00
- task: T-141
- topic: upstream-sync,account-removal
- code: frame/src/domain/voice/settings.svelte.ts, upstream-merge-report.md
- rests-on: ASM-004
- tags: upstream-merge,conflicts,voice
- refines: FND-017
- distinct: DEC-003, DEC-013
- related: ASM-004, FND-008, DEC-009, DEC-014
- history: 2026-11-27T06:25:00+01:00 reynan via reynan-claude: created
- history: 2026-11-27T06:25:00+01:00 reynan via reynan-claude: approved
- history: 2026-11-27T06:43:00+01:00 reynan via reynan-claude: changed — rests on ASM-004
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — refines FND-017
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct DEC-003
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related ASM-004
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-008
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related DEC-009
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct DEC-013
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — related DEC-014

## Observation

The 15 upstream commits after 9997ed745 (up to a99a6411a) add exactly one new conflicted file to the upstream merge: frame/src/domain/voice/settings.svelte.ts (fork 6b70e035e removed the Zephium AI voice options; upstream f291362b2 releases settings listeners on failure or restart). The other 25 conflicted files are unchanged; 26 in total. Two of the 15 commits bump Rust deps (dirs 7.0.0, rfd 0.18.0).

## Evidence

git merge-tree --write-tree --name-only main 9997ed745 vs main upstream/main on 2026-11-27 (main at 73ed514bf)
