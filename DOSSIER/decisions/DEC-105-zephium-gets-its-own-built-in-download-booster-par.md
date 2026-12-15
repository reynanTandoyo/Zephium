<!-- dossier-format: 1 -->
# DEC-105 · Zephium gets its own built-in download booster (parallel HTTP Range parts, resum

- kind: decision
- status: approved
- created: 2026-12-15T22:17:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T22:17:16+01:00 by reynan
- valid-from: 2026-12-15T22:17:16+01:00
- topic: modes
- history: 2026-12-15T22:17:16+01:00 reynan via reynan-claude: created
- history: 2026-12-15T22:17:16+01:00 reynan via reynan-claude: approved

## Decision

Zephium gets its own built-in download booster (parallel HTTP Range parts, resumable across restarts, retries, optional speed limit and scheduling, fallback to the normal download) in the existing downloads code; AB Download Manager is not copied in and video grabbing is not added.

## Reason

reynan: other users might not have IDM installed; agreed to the built-in booster ('ok add the download booster to todo.md')

## Rejected

Copying AB Download Manager source: Kotlin/JVM, would ship a second app; IDM-style video grabbing: fragile and against site terms
