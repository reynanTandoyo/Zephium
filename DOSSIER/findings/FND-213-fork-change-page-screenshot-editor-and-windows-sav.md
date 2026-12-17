<!-- dossier-format: 1 -->
# FND-213 · Fork change: page screenshot editor and Windows save dialog (T-1106, T-1126)

- kind: finding
- status: approved
- created: 2026-12-17T08:42:15+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T08:42:15+01:00 by reynan
- valid-from: 2026-12-17T08:42:15+01:00
- task: T-1126
- topic: upstream-sync
- history: 2026-12-17T08:42:15+01:00 reynan via reynan-claude: created
- history: 2026-12-17T08:42:15+01:00 reynan via reynan-claude: approved

## Observation

The fork changed upstream's page screenshot feature: one-step region capture, new markup tools and flyouts (batch 26, T-1106), and on Windows Save opens the system save dialog directly through rfd with the main window as owner, because the dialog plugin's main-thread hand-off never returned in the installed app (T-1126).

## Upstream files edited

- desktop/src/screenshot.rs: pick_save_path (Windows: rfd::FileDialog on the blocking thread with set_parent; other platforms: the plugin's blocking_save_file with set_parent); one diagnostics line per save outcome instead of eprintln
- frame/src/features/screenshot/** (ScreenshotOverlay.svelte, ToolOptions.svelte, markup-model.ts, tests): tools, flyouts, text tool, one-step region, Save state reset when the editor closes
- frame/src/app/browser/Shell.svelte: page.screenshot goes straight to region capture

## Merge notes

If upstream changes save_screenshot, keep the Windows rfd path unless upstream's own dialog call is proven to open in the installed app. Keep the frame's saving reset on close.
