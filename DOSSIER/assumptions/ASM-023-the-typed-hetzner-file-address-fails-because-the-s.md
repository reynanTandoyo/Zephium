<!-- dossier-format: 1 -->
# ASM-023 · The typed Hetzner file address fails because the server closes TLS for a browser

- kind: assumption
- status: approved
- created: 2026-12-18T13:17:45+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T13:17:45+01:00 by reynan
- valid-from: 2026-12-18T13:17:45+01:00
- state: open
- task: T-1153
- topic: modes
- settle-by: Batch 30 live check: type the Hetzner address in Zephium and in Chrome; read the new navigation failure kind line
- history: 2026-12-18T13:17:45+01:00 reynan via reynan-claude: created
- history: 2026-12-18T13:17:45+01:00 reynan via reynan-claude: approved

## Assumption

The typed Hetzner file address fails because the server closes TLS for a browser User-Agent without a same-host referer (FND-236), not because of a Zephium view bug; Chrome would fail the same way.

## Reason

T-1153 landed a view-keeping fix without proving the cause live; FND-236 explains link vs typed vs curl
