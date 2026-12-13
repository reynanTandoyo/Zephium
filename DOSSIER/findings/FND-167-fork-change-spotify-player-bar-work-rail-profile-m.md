<!-- dossier-format: 1 -->
# FND-167 · Fork change: Spotify player bar, Work rail profile, mail selection colour (T-806, T-807, T-808)

- kind: finding
- status: approved
- created: 2026-12-13T08:22:00+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T08:22:00+01:00 by reynan
- valid-from: 2026-12-13T08:22:00+01:00
- task: T-806
- topic: upstream-sync
- history: 2026-12-13T08:22:00+01:00 reynan via reynan-claude: created
- history: 2026-12-13T08:22:00+01:00 reynan via reynan-claude: approved

## Observation

Upstream edits, minimal: crates/zephium-engine/src/host/media.rs (CHOOSE_JS gains spotifyBar/clock/sessionPlaying; MEDIA_WATCH_JS reads Spotify's player bar via spotifyReport and read(), observes the play/pause button and position label, re-reads each second while playing; MEDIA_ACTION_JS presses Spotify's play/pause button, refuses seek/pip there) with tests in scripts/test-automatic-pip.mjs; frame/src/app/browser/Shell.svelte drops tools={!inWork} so Work's rail keeps the profile shelf (upstream showed its account button there, which the fork removed in 6b70e035e), test in app/browser/tests/RailDockModes.component.test.ts. Fork-only: frame/src/domain/mail/sanitize.ts FRAME_STYLE gets its own ::selection colour (the app's is derived from the theme text colour and Chromium's highlight inheritance carries it into the white mail sheet, invisible in dark themes). Merge note: if upstream changes CHOOSE_JS or the Dock tools/foot props, keep the Spotify path and the Work profile.
