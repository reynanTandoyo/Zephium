<!-- dossier-format: 1 -->
# FND-229 · Batch 28 live passes: screenshot Save opens the dialog, cancel and save work, se

- kind: finding
- status: approved
- created: 2026-12-18T09:58:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T09:58:27+01:00 by reynan
- valid-from: 2026-12-18T09:58:27+01:00
- task: T-1132
- tags: live-test
- topic: testing
- history: 2026-12-18T09:58:27+01:00 reynan via reynan-claude: created
- history: 2026-12-18T09:58:27+01:00 reynan via reynan-claude: approved

## Observation

Batch 28 live passes: screenshot Save opens the dialog, cancel and save work, second capture saves (T-1132); float card: minimise closes it, restore hides the stray window, x logs 'closed button', Escape 'closed escape' (T-1128, T-1133); typed file address asks 'Allow downloads' and downloads (T-1136); a small known-size file logs 'boost declined (small)' (T-1138); German Settings sidebar shows 'Farben' (T-1139); session log clean (no panics, addresses or file names)

## Evidence

target/plan28/s/*.jpg, target/plan28/shot1.png 752x529, shot2.png; diagnostics sessions -16308 and -25504
