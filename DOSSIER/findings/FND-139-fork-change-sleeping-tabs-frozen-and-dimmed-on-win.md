<!-- dossier-format: 1 -->
# FND-139 · Fork change: Sleeping tabs frozen and dimmed on Windows (T-772, DEC-080)

- kind: finding
- status: approved
- created: 2026-12-12T02:09:00+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T02:09:00+01:00 by reynan
- valid-from: 2026-12-12T02:09:00+01:00
- task: T-772
- topic: upstream-sync
- history: 2026-12-12T02:09:00+01:00 reynan via reynan-claude: created
- history: 2026-12-12T02:09:00+01:00 reynan via reynan-claude: approved
- history: 2026-12-12T03:11:42+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Fork-only frame/src/features/tabs/lib/tab-asleep.ts. Edits to upstream: crates/zephium-ipc/src/lib.rs (TabAvailability::Frozen 'frozen'; regenerate bindings.ts), crates/zephium-app/src/shell/view_lifecycle.rs (frozen set, frozen_asleep, refresh_frozen, shows_frozen, Windows only; notification-gate read retried after 30 s and gate/frozen-count diagnostics), shell/projections.rs, crates/zephium-engine/src/host/discard.rs (reason logged when a page stays loaded), crates/zephium-engine/src/host/site_permissions.rs (snapshot stage diagnostics; an entry that cannot name a page no longer makes the sleep gate's read fail, FND-143), frame TabRow.svelte and TabRail.svelte (dimmed look).

## Evidence

Commits on fix/batch16 (2026-12-11/12); current file list from git diff --name-status upstream/main...HEAD.
