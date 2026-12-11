<!-- dossier-format: 1 -->
# FND-091 · Fork change: Rail shelf, pinned buttons, popup frame, rail mode size, tab marquee (T-235, T-231, T-232, T-236, T-237)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-235
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Rail shelf, pinned buttons, popup frame, rail mode size, tab marquee (T-235, T-231, T-232, T-236, T-237)

`Shell.svelte` (compact `<Dock>` keeps the profile and tools shelf in Mail and Calendar modes), `PinnedExtensions.svelte` (a pinned, enabled extension always shows a button; disabled with a tooltip where the page has no action), `crates/zephium-engine/src/host/webext_windows_popup.rs` (DWM border colour and dark mode matched to the theme; not natively verified), `ModeWord.svelte` and the rail search tile sized like a rail tab (`--row-sidebar`), `frame/src/features/tabs/lib/marquee.ts` and `TabRow.svelte` (long titles scroll on hover, focus and for the active tab; reduced motion keeps the fade), tests `RailDockModes`, `RailBesidePanel`, `ModeRailSize`, `PinnedExtensions`, `TabRowMarquee`, `marquee`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
