<!-- dossier-format: 1 -->
# FND-403 · Fork change: small window buttons, maximize and links from other apps as tabs

- kind: finding
- status: approved
- created: 2027-01-02T02:12:40+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T02:12:40+01:00 by reynan
- valid-from: 2027-01-02T02:12:40+01:00
- task: T-1578
- topic: upstream-sync
- history: 2027-01-02T02:12:40+01:00 reynan via reynan-claude: created
- history: 2027-01-02T02:12:40+01:00 reynan via reynan-claude: approved

## Observation

Upstream edits: MiniToolbar.svelte (40 px bar on Windows, maximize button, double click on the bar), MiniApp.svelte, desktop/src/mini.rs (MiniIntent::Maximize, square corners while maximized, event zephium:mini-maximized), zephium-app shell/mini.rs, shell/mod.rs and api.rs (MiniResized carries maximized, the maximized size is never remembered), shell/tabs.rs and the settings catalog (links from other apps open as a new tab by default, upstream opens the small window), docs/architecture.md. Merge note: keep new-tab as the default and the maximized flag in MiniResized.

## Evidence

commits 8cfbc8ab9, 2693e8725, b7e49955d
