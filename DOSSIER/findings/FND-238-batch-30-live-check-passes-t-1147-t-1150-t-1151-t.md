<!-- dossier-format: 1 -->
# FND-238 · Batch 30 live check passes (T-1147, T-1150, T-1151, T-1152); typed Hetzner fails in Chrome too

- kind: finding
- status: approved
- created: 2026-12-18T15:19:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T15:19:27+01:00 by reynan
- valid-from: 2026-12-18T15:19:27+01:00
- topic: modes
- history: 2026-12-18T15:19:27+01:00 reynan via reynan-claude: created
- history: 2026-12-18T15:19:27+01:00 reynan via reynan-claude: approved

## Observation

Mail Send with a 200 KB attachment is refused at once with 'attachments are too large together' (T-1147). Restored paused boost: card Resume works with only New Tab open (T-1150); no 'journal not saved' at pause or quit (T-1151). Hetzner from link boosted and finished (T-1152). Typed Hetzner address: Zephium 'Can't open' (kind=Other) and Chrome ERR_EMPTY_RESPONSE, so ASM-023 holds (T-1153). Session logs clean.
