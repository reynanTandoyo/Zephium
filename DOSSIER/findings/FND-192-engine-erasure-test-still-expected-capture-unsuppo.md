<!-- dossier-format: 1 -->
# FND-192 · Engine erasure test still expected capture Unsupported after T-951 made Windows

- kind: finding
- status: approved
- created: 2026-12-15T02:12:31+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T02:12:31+01:00 by reynan
- valid-from: 2026-12-15T02:12:31+01:00
- task: T-951
- topic: testing
- history: 2026-12-15T02:12:31+01:00 reynan via reynan-claude: created
- history: 2026-12-15T02:12:31+01:00 reynan via reynan-claude: approved

## Observation

Engine erasure test still expected capture Unsupported after T-951 made Windows capture

## Evidence

cargo test -p zephium-engine 2026-12-15: rejected_erasure_dispatch_blocks_create_navigation_and_spare_synchronously; now expects Rejected on Windows.
