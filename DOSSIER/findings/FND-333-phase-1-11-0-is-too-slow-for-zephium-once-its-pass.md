<!-- dossier-format: 1 -->
# FND-333 · phase 1.11.0 is too slow for Zephium once its pass record is full

- kind: finding
- status: retired
- created: 2026-12-27T04:57:51+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-27T04:57:51+01:00 by reynan
- valid-from: 2026-12-27T04:57:51+01:00
- task: T-1295
- topic: process
- valid-until: 2026-12-27T19:27:17+01:00
- retired-reason: Fixed in later phase versions: with 2.3.0 the full audit of all 2177 groups finished in 66 minutes on 2026-12-27.
- history: 2026-12-27T04:57:51+01:00 reynan via reynan-claude: created
- history: 2026-12-27T04:57:51+01:00 reynan via reynan-claude: approved
- history: 2026-12-27T19:27:17+01:00 reynan via reynan-claude: retired — Fixed in later phase versions: with 2.3.0 the full audit of all 2177 groups finished in 66 minutes on 2026-12-27.

## Observation

phase keeps every path a test read in one file and writes the whole file again after nearly each test. With all 2165 groups recorded it is 1.24 GB: a frame test then waits about 17 s, 3 to 4 tests a minute instead of 39. A full run does not finish in 2 hours, so --all and --audit wait for phase 1.14.0 (issue 51). Do not start a cycle before that.

## Evidence

full runs of 2026-12-27: 73 min from an empty record, stopped after 120 min at 1575 of 2165 with a full one
