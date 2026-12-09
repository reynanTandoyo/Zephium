<!-- dossier-format: 1 -->
# HOW-002 · Check how far the fork is behind upstream

- kind: howto
- status: approved
- created: 2026-11-26T23:36:12+01:00
- author: reynan
- via: reynan-claude
- software: git
- topic: upstream-sync
- tags: upstream-merge,git
- related: DEC-014
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-26T23:36:12+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-014
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Purpose

See the official changes the fork does not have yet, read-only.

## Steps

1. git fetch upstream. 2. git rev-list --left-right --count main...upstream/main (left: fork only, right: upstream only). 3. Before a merge, analyse read-only with git merge-tree --write-tree --name-only --messages main upstream/main and rewrite upstream-merge-report.md. 4. Plan the merge in TODO.md through todo and merge only after the person approves.

## Traps

The upstream push URL is set to DISABLED on purpose; never push there. Never cherry-pick upstream commits (DEC-014).

## Tested with

git on Windows 11, 2026-11-26
