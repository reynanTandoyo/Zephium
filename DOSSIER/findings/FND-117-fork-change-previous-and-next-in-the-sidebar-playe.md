<!-- dossier-format: 1 -->
# FND-117 · Fork change: Previous and next in the sidebar player (T-693)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-693
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Previous and next in the sidebar player (T-693)

edits to upstream files: `crates/zephium-engine/src/host/media.rs` (`skipControl` in the shared `CHOOSE_JS` prelude finds the site's own previous or next button on YouTube (`.ytp-prev-button`/`.ytp-next-button`), YouTube Music (`ytmusic-player-bar .previous-button`/`.next-button`) and Spotify (`control-button-skip-back`/`-forward`), shown and enabled, else none; the watch reports `b`/`f`, the action presses it), `crates/zephium-core/src/media.rs` (`MediaSnapshot.can_previous`/`can_next`, `b`/`f` optional in `parse_report`), `crates/zephium-core/src/ports/engine.rs` (`MediaAction::Previous`/`Next`), `crates/zephium-ipc/src/lib.rs` (`MediaPlayerView.can_previous`/`can_next`, `MediaPlayerAction::Previous`/`Next`), `crates/zephium-app/src/shell/media.rs` and its tests, `frame/src/domain/media-player/player.svelte.ts` (`previous`, `next`), `frame/src/features/media/components/MediaPlayer.svelte` (buttons beside play/pause, only while the site has them), `media_previous`/`media_next` messages, `MediaPlayer` and `RailPlayer` component tests. The thumbnail stays the site icon: page artwork would need a remote image fetch

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
