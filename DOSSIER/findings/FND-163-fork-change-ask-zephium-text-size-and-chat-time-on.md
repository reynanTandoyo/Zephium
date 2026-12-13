<!-- dossier-format: 1 -->
# FND-163 · Fork change: Ask Zephium text size and chat time on open (T-803, T-804, T-805)

- kind: finding
- status: approved
- created: 2026-12-13T08:00:08+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T08:00:08+01:00 by reynan
- valid-from: 2026-12-13T08:00:08+01:00
- task: T-805
- topic: upstream-sync
- history: 2026-12-13T08:00:08+01:00 reynan via reynan-claude: created
- history: 2026-12-13T08:00:08+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: frame/src/features/assist/components/assist-text-size.css (per-size type tokens on .assist-host[data-assist-size]); crates/zephium-store/src/assist_sessions.rs save_messages skips the write and keeps updated_ms when the rewritten tail equals what is stored (T-803). Upstream edits, minimal: AssistPanel.svelte (import the css, data-assist-size from preference assist.font-size), HistoryView.svelte and PersonMessage.svelte (fixed px font sizes to calc() of --text-body/--text-label, same px at the default 13), AiPage.svelte (one PreferenceSelect row), settings/lib/catalog.ts (assist.font-size field), domain/preferences defaults (assist.font-size=app), crates/zephium-core/src/preferences.rs (KEYS entry and value rule: app or INTERFACE_SIZES), frame/messages/*.json (ask2_settings_text_size, _desc, ask2_text_size_app). Merge note: keep these edits when upstream changes those files; the css size table must match styles/axes/type.css.
