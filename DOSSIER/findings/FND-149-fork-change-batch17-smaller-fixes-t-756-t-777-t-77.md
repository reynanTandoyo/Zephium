<!-- dossier-format: 1 -->
# FND-149 · Fork change: batch17 smaller fixes (T-756, T-777, T-778, T-783, T-784, T-785, T-786, T-776)

- kind: finding
- status: approved
- created: 2026-12-12T14:25:07+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T14:25:07+01:00 by reynan
- valid-from: 2026-12-12T14:25:07+01:00
- task: T-788
- topic: upstream-sync
- history: 2026-12-12T14:25:07+01:00 reynan via reynan-claude: created
- history: 2026-12-12T14:25:07+01:00 reynan via reynan-claude: approved

## Observation

Upstream edits: crates/zephium-engine/src/platform/windows/content_filter.rs (extracted_request_host helper outside the WebResourceRequested callback, T-756); desktop/src/lib.rs (mail_search_stop registration T-777; extension-name address checks T-778); T-778 extension page tabs: ipc lib.rs (TabView.extension_name), app shell projections.rs, engine_events.rs, extension_actions.rs, webext.rs, mod.rs, tests/mod.rs, frame AddressField.svelte, address-model.ts, tab-icon.ts, TabRow/TabRail/SpacePeek.svelte with fork-only app shell/extension_page_marks.rs and its test; frame Composer.svelte and work bar ModelPicker.svelte (Ask bar fit, T-783); frame dock ToolShelf.svelte (T-784); app shell/view_lifecycle.rs with shell/tests/view_lifecycle.rs and shell/tests/mod.rs (refusal kept across passes, T-785; adds to FND-139); frame settings catalog.ts with fork-only settings/lib/sleep-help.ts (T-786); frame vitest.component.setup.ts (Chromium 159 iframe view-transition workaround, T-776) and work Lift.svelte (morph helper). Fork-only mail: domain/mail/search-hits.ts, engine search session in zephium-mail.

## Evidence

Merges on fix/batch17 (2026-12-12); file list from git diff --name-status upstream/main...HEAD.
