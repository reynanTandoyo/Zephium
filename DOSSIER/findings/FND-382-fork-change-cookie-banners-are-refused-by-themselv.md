<!-- dossier-format: 1 -->
# FND-382 · Fork change: cookie banners are refused by themselves (T-1466)

- kind: finding
- status: approved
- created: 2026-12-29T11:21:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T11:21:55+01:00 by reynan
- valid-from: 2026-12-29T11:21:55+01:00
- task: T-1486
- topic: upstream-sync
- history: 2026-12-29T11:21:55+01:00 reynan via reynan-claude: created
- history: 2026-12-29T11:21:55+01:00 reynan via reynan-claude: approved
- history: 2026-12-29T17:09:30+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Fork-only: crates/zephium-consent (library, rules, own.json, accept-only.txt, run.js; provenance in assets/UPSTREAM.md), crates/zephium-engine/src/host/consent.rs, crates/zephium-engine/src/platform/windows/consent_frames.rs, crates/zephium-app/src/shell/consent.rs. Small edits in upstream files: core preferences.rs (blocker.cookie_banners, cookie_list_on), core ports/engine.rs (EngineEvent::CookieBanner, refuse_cookie_banner), engine lib.rs, host mod.rs, construction.rs, navigation.rs, platform windows/mod.rs, app shell mod.rs, engine_events.rs, blocker_sites.rs (protection_on), desktop lib.rs (optional_list_on), settings ProtectionControls.svelte, catalog.ts, search-words.ts, docs/security-model.md. The old switch Block cookie notices is gone and must not come back in a merge: the list follows the choice (on only for Only hide). Also (2026-12-29, T-1567 to T-1574): zephium-blocker-update optional_lists.rs drops the cookie parts of the annoyances list unless Only hide is chosen; run.js counts real clicks, with two lists of rules that refuse without one; a changed list choice and an official update rebuild the rules with the optional lists (zephium-blocker-service lib.rs, core ports/blocker.rs, app shell blocker.rs).

## Evidence

Commits 3be0f88b9, ced082bf9, 506d2d01, f63b85b0, da9b90f40 on main, 2026-12-29.
