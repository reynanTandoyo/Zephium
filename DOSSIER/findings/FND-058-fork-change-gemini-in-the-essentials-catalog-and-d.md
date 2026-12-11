<!-- dossier-format: 1 -->
# FND-058 · Fork change: Gemini in the Essentials catalog and DEFAULT_ESSENTIALS (whatsapp, github, youtube, claude, gemini, spotify)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Gemini in the Essentials catalog and `DEFAULT_ESSENTIALS` (whatsapp, github, youtube, claude, gemini, spotify)

`crates/zephium-app/src/shell/kept_sites.rs`, `assets/kept-sites/gemini.rgba`, `frame/src/features/onboarding/{lib/catalog.ts,marks/gemini.svg,components/Onboarding.svelte}`; onboarding keeps the defaults when its Essentials step first opens with nothing kept; Gmail and Google Calendar are no longer in the catalog (T-172, their marks marks/gmail.svg and marks/google-calendar.svg deleted); a profile that already keeps them has ordinary kept tabs

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
