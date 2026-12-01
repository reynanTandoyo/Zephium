<!-- dossier-format: 1 -->
# FND-008 · Upstream is 15 commits past the analysed merge target

- kind: finding
- status: approved
- created: 2026-11-26T23:35:25+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:25+01:00 by reynan
- valid-from: 2026-11-26T23:35:25+01:00
- task: T-141
- topic: upstream-sync
- code: upstream-merge-report.md
- rests-on: ASM-004
- tags: upstream-merge,merge-target
- related: FND-019, FND-017
- distinct: DEC-014, DEC-003, DEC-013
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: approved
- history: 2026-11-27T06:43:00+01:00 reynan via reynan-claude: changed — rests on ASM-004
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-019
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct DEC-014
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-017
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct DEC-003
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct DEC-013

## Observation

On 2026-11-26 upstream/main is a99a6411a (tags up to v1.0.5): 261 commits not in fork main, fork has 162 of its own, merge base 0a53d5c4e (2026-11-13). The merge plan T-141 and upstream-merge-report.md analysed 9997ed745 (2026-11-23); 15 newer upstream commits are not analysed yet. The upstream remote had been missing locally and was re-added with push disabled (push URL DISABLED).

## Evidence

git fetch upstream; git rev-list --left-right --count main...upstream/main; git rev-list --count 9997ed745..upstream/main
