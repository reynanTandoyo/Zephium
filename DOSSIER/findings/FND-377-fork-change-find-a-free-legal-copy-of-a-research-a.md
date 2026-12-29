<!-- dossier-format: 1 -->
# FND-377 · Fork change: find a free legal copy of a research article (T-1549)

- kind: finding
- status: approved
- created: 2026-12-29T04:13:44+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T04:13:44+01:00 by reynan
- valid-from: 2026-12-29T04:13:44+01:00
- task: T-1549
- topic: upstream-sync
- history: 2026-12-29T04:13:44+01:00 reynan via reynan-claude: created
- history: 2026-12-29T04:13:44+01:00 reynan via reynan-claude: approved

## Observation

Fork-only files: crates/zephium-engine/src/host/article_id.rs (fixed script reads the DOI meta tags), desktop/src/free_copy.rs (command free_copy_find: one request to api.openalex.org with the DOI only, after a click, no cookies, no log of the DOI). Edited upstream files: one line each in engine host/mod.rs and lib.rs, desktop/src/lib.rs, ai_coverage_commands.txt, docs/security-model.md, frame SiteDetailsBody.svelte. Unpaywall's own service is not used because it wants a mail address in every request.

## Evidence

commit 45bcbf92
