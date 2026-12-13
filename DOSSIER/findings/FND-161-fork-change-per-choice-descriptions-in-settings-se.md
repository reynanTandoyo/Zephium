<!-- dossier-format: 1 -->
# FND-161 · Fork change: per-choice descriptions in settings selects (T-800)

- kind: finding
- status: approved
- created: 2026-12-12T23:56:50+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T23:56:50+01:00 by reynan
- valid-from: 2026-12-12T23:56:50+01:00
- task: T-800
- topic: upstream-sync
- history: 2026-12-12T23:56:50+01:00 reynan via reynan-claude: created
- history: 2026-12-12T23:56:50+01:00 reynan via reynan-claude: approved

## Observation

Upstream edits (small, opt-in props): frame/src/shared/ui/SettingsRow/SettingsRow.svelte gains descriptionContent (a Snippet drawn in the description paragraph); frame/src/shared/ui/Select/Select.svelte (already fork-edited) gains describedby (aria-describedby on the trigger) and steady (the trigger keeps the width of its widest choice). Fork-owned: features/settings lib/catalog.ts options may carry description; PreferenceSelect.svelte stacks all choice descriptions in one grid cell, shows and announces the picked one. Keys pref_performance_memory_option_0/1/2_help; pref_performance_memory_help kept for settings search.

## Evidence

Worker commit 70860e245, merge d7eea6a3f, keys 2b4490f59 and the steady fix on fix/batch17, 2026-12-12/13.
