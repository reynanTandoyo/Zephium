<!-- dossier-format: 1 -->
# FND-147 · Fork change: camera and microphone on Windows (T-781, T-787, DEC-083)

- kind: finding
- status: approved
- created: 2026-12-12T14:25:07+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T14:25:07+01:00 by reynan
- valid-from: 2026-12-12T14:25:07+01:00
- task: T-787
- topic: upstream-sync
- history: 2026-12-12T14:25:07+01:00 reynan via reynan-claude: created
- history: 2026-12-12T14:25:07+01:00 reynan via reynan-claude: approved
- history: 2026-12-12T14:44:01+01:00 reynan via reynan-claude: changed — section Observation
- history: 2026-12-12T22:33:46+01:00 reynan via reynan-claude: changed — section Observation, section Evidence

## Observation

Fork-only: engine host/capture_tracker.js, capture_watch.rs, media_devices.js/.rs; core media_devices.rs; ipc media_devices.rs; store site_media_devices_v12.sql and hub/site_media_devices.rs, actor/site_media_devices.rs; app actor/site_media_devices.rs, shell/site_media_devices.rs and its test; desktop/src/site_media_devices.rs; frame media-devices.ts and SiteMediaDevices.svelte with tests. FORK_META v12 = 0x3df1_9de7_fe4e_6201 (table site_media_devices, not in upstream META, LES-002). Upstream edits (hooks): engine host/mod.rs, construction.rs, navigation.rs, scripts.rs, lib.rs; core lib.rs, ports/engine.rs, ports/store.rs; ipc lib.rs; store actor.rs, hub/mod.rs, hub/deletion.rs; app api.rs, actor/mod.rs, actor/mailbox.rs, shell/mod.rs, shell/blocker.rs, shell/profile_deletion.rs, shell/tests/mod.rs; desktop/src/lib.rs; frame SiteDetailsBody.svelte, domain/permissions/index.ts and three test mocks. Merge note: builtin scripts id 13 (capture tracker; 10 to 12 are test script ids) and id 9 (device choice) must stay before the discard bootstrap id 1; id 8 is the passkey guard. T-795: fork-only desktop/src/capture_menu.rs (indicator and tab menu texts naming only what is in use); SiteMediaDevices.svelte uses the Disclosure menu (shared Select would add 126,766 B to SiteDetailsBody); media-devices.ts deviceNames drops trailing USB ids. Upstream edits: desktop/src/lib.rs (TabMenuContext gains capture_camera, capture_microphone; build_tab_menu), frame domain/tabs/tabs.svelte.ts, CaptureControl.svelte and its test, TabRowMedia test.

## Evidence

Commits 4ef3f4b6c and 9d14f2a8d, merge 4ffa6e188; T-795 commit 7686be64a, merge 191f879e8 on fix/batch17 (2026-12-12).
