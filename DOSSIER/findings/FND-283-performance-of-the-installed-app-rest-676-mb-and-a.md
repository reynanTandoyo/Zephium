<!-- dossier-format: 1 -->
# FND-283 · Performance of the installed app: rest 676 MB and about 1% of a core; views open

- kind: finding
- status: approved
- created: 2026-12-25T21:33:58+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T21:33:58+01:00 by reynan
- valid-from: 2026-12-25T21:33:58+01:00
- topic: modes
- history: 2026-12-25T21:33:58+01:00 reynan via reynan-claude: created
- history: 2026-12-25T21:33:58+01:00 reynan via reynan-claude: approved

## Observation

Performance of the installed app: rest 676 MB and about 1% of a core; views open in under 0.5 s; no memory growth after 48 switches; heavy are only the Resources page (about 45% of a core) and mail server loads (14% over 2 s)

## Evidence

2026-12-25, build eda59586, another project testing beside it; scripts in target/plan33 (perf*.mjs, gpu.ps1). The notice about old browsing data stood although private-runtime held 0 MB.
