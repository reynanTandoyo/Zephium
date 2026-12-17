<!-- dossier-format: 1 -->
# DEC-121 · Fork features are Windows-only from the cycle after batch 27; macOS is ignored, not deleted

- kind: decision
- status: approved
- created: 2026-12-17T07:43:56+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T07:43:56+01:00 by reynan
- valid-from: 2026-12-17T07:43:56+01:00
- standing: yes
- tags: macos,windows
- topic: process
- revisit-if: reynan starts using or supporting a Mac
- history: 2026-12-17T07:43:56+01:00 reynan via reynan-claude: created
- history: 2026-12-17T07:43:56+01:00 reynan via reynan-claude: approved

## Decision

From the cycle after batch 27, the fork's own features are built for Windows only. macOS is ignored, not deleted: upstream's macOS code stays untouched, new fork-only features get no macOS code (on macOS they are simply absent), and planned macOS-only work is dropped. Mac code already written (float card adapter, download takeover) stays.

## Reason

reynan will never use Zephium on a Mac (2026-12-17: 'I will never buy a macos anyway'); macOS-only work cost about 10-15% of coding and could never be tested here. Applied after batch 27 finishes ('do this after this cycle is finish').

## Rejected

Deleting all macOS code: a large risky change across hundreds of upstream files that would conflict on every upstream merge, for no gain on Windows.
