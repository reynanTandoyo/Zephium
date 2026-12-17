<!-- dossier-format: 1 -->
# FND-217 · Download booster live check: works in-session, lost across restart, rustls refused by Hetzner

- kind: finding
- status: approved
- created: 2026-12-17T13:18:32+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T13:18:32+01:00 by reynan
- valid-from: 2026-12-17T13:18:32+01:00
- task: T-1019
- topic: modes
- history: 2026-12-17T13:18:32+01:00 reynan via reynan-claude: created
- history: 2026-12-17T13:18:32+01:00 reynan via reynan-claude: approved

## Observation

Live check batch 27 (2026-12-17, build 795803c0): the download booster works within one session. go.dev/dl.google.com, 75.5 MB, 8 parts: 'boost took over (parts=8)', panel shows '7 connections', the 1 MB/s limit holds at about 0.9 MB/s, pause and resume work, and every file is byte-identical to curl. But closing Zephium deletes the boosted staging folder, so restore always fails ('boost restore failed (missing_file)', T-1134). Hetzner hosts refuse the booster's rustls client (declined network, falls back fine, T-1135). Typed file addresses never download (T-1136).

## Evidence

zephium-diagnostics.log sessions -11680, -42264, -42712; sha256 d32fac0b... equal for 4 boosted runs; target/plan27/g*.jpg, l4c.png, r1c.png
