<!-- dossier-format: 1 -->
# FND-311 · Reader view probably shows only the first part of long articles: it uses the pag

- kind: finding
- status: approved
- created: 2026-12-26T11:21:07+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T11:21:07+01:00 by reynan
- valid-from: 2026-12-26T11:21:07+01:00
- task: T-1244
- topic: modes
- history: 2026-12-26T11:21:07+01:00 reynan via reynan-claude: created
- history: 2026-12-26T11:21:07+01:00 reynan via reynan-claude: approved

## Observation

Reader view probably shows only the first part of long articles: it uses the page read made for the AI, capped at 320 nodes, 32 KB and 256 items, with every link counted. Not yet proven on a page.

## Evidence

reynan's report 2026-12-26; diagnostics log extract_ok blocks=9 words=706 and blocks=10 words=441; page_reader.rs read::passages, semantic_observation.rs WHOLE_PAGE, semantic_read.rs EXTRACTION
