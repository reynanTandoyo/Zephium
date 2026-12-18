<!-- dossier-format: 1 -->
# FND-244 · Batch 31 live check (Zephium Custom 1.0.5, 2026-12-18 23:40-23:48): PASS 2 MB at

- kind: finding
- status: approved
- created: 2026-12-18T23:48:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T23:48:14+01:00 by reynan
- valid-from: 2026-12-18T23:48:14+01:00
- task: T-1167
- topic: mail
- history: 2026-12-18T23:48:14+01:00 reynan via reynan-claude: created
- history: 2026-12-18T23:48:14+01:00 reynan via reynan-claude: approved

## Observation

Batch 31 live check (Zephium Custom 1.0.5, 2026-12-18 23:40-23:48): PASS 2 MB attachment sent to own address, arrives byte-identical (chunked upload T-1154: upload_begin, send_staged ok); PASS 95 KB plain-text draft saved and reopened in full, then deleted; PASS invitation card loads through the backend parse (invitation_parse ok=true, T-1156); PASS --mcp-bridge refuses an unknown app with no_key and bad arguments with bad_arguments, exit 2, app keeps running; PASS boost took over the Hetzner 100MB link (parts=8) and the new decline line names kind=request io=UnexpectedEof without an address (T-1155); log 230 lines, no panic, no address or path. Filed: T-1167 reply card shows 1 January 1970, T-1164 deleted mails stay in all-folders search, T-1165 search ok=false without cause, T-1166 attachment size 2.0 vs 2.2 MB.
