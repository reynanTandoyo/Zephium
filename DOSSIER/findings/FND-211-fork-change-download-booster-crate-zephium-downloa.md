<!-- dossier-format: 1 -->
# FND-211 · Fork change: download booster crate (zephium-download-booster)

- kind: finding
- status: approved
- created: 2026-12-17T07:03:04+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T07:03:04+01:00 by reynan
- valid-from: 2026-12-17T07:03:04+01:00
- task: T-1003
- topic: upstream-sync
- title: Fork change: download booster and Save video (T-986, T-987)
- history: 2026-12-17T07:03:04+01:00 reynan via reynan-claude: created
- history: 2026-12-17T07:03:04+01:00 reynan via reynan-claude: approved
- history: 2026-12-17T08:42:04+01:00 reynan via reynan-claude: changed — field title, section Observation, section Fork-only files, section Upstream files edited, section Merge notes

## Observation

The fork adds its own download booster (crates/zephium-download-booster) and a Save video button that downloads plain mp4/webm videos through it. Batch 27, T-1002..T-1025.

## Fork-only files

crates/zephium-download-booster/ (whole crate); crates/zephium-core/src/video_save.rs; crates/zephium-engine/src/host/downloads/boost.rs, boost_policy.rs; crates/zephium-engine/src/host/video_save.rs, video_save.js; frame/src/features/settings/tests/DownloadPreferences.component.test.ts

## Upstream files edited

Cargo.toml, Cargo.lock (new crate and its deps); PROJECT_STRUCTURE.md (one line); zephium-core downloads.rs (booster preferences, journal store calls, connections/scheduled_at view fields, SetBooster/SetSpeedLimit/Later calls), lib.rs, ports/engine.rs (set_video_save_label); zephium-engine Cargo.toml (WKHTTPCookieStore for default builds), host/downloads.rs, downloads/{platform_windows,platform_macos,recovery,ui}.rs, download_files*.rs, host/{mod,construction,navigation}.rs, lib.rs; zephium-store migrations.rs (v42 download_boosts), hub/downloads.rs, hub/deletion.rs, actor/tests.rs; zephium-webext-macos downloads.rs, bin/lab/data.rs (new view fields); desktop/src/lib.rs (Save video label); frame/messages/*.json (booster and save video texts); frame domain/downloads, features/downloads, features/settings (DownloadPreferences.svelte, lib/catalog.ts); frame/src/shared/ipc/bindings.ts (regenerated).

## Merge notes

Upstream has no booster. Store migration v42 is fork-only: if upstream adds its own v42, renumber the fork migration after theirs and update the schema fingerprint. On conflicts in engine downloads code keep upstream behaviour and re-apply the boost hooks (admit at Persisted, finish_boosted, native None handling). Regenerate bindings.ts after merging.
