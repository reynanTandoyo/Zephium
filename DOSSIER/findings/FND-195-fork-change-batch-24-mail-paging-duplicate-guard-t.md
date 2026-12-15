<!-- dossier-format: 1 -->
# FND-195 · Fork change: batch 24 (mail paging, duplicate guard, translate, extension rows, colours)

- kind: finding
- status: approved
- created: 2026-12-15T21:41:37+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T21:41:37+01:00 by reynan
- valid-from: 2026-12-15T21:41:37+01:00
- task: T-978
- topic: upstream-sync
- history: 2026-12-15T21:41:37+01:00 reynan via reynan-claude: created
- history: 2026-12-15T21:41:37+01:00 reynan via reynan-claude: approved

## Observation

Upstream files edited in batch 24 (2026-12-15): frame/src/features/extensions/components/ExtensionActions.svelte (T-978: rows only for extensions not pinned to the sidebar; the action-shortcut effect finds a pinned extension's sidebar button [data-pinned-extension] instead of the hidden row; marked 'Fork (T-978)'), its test ExtensionsSection.component.test.ts (pinned-row tests; the old unpin-from-row test became a full case and a room case), frame/messages/*.json (13 locales: mail_error_already_added), frame/src/shared/ipc/bindings.ts (regenerated: MailErrorV1 already_added). Fork-only files changed: crates/zephium-mail imap.rs (headers pages by real UIDs via UID SEARCH over a widening window, T-972), error.rs (MailError::AlreadyAdded), tests/fake_imap (answers UID-range SEARCH; slow-search mode stalls only text searches), desktop/src/mail.rs (address_taken guard, T-973), account-setup (known addresses block sign-in), TranslateBar (select in the same_language notice, T-975), MessageList colours with DEC-055 weights kept (T-976), TimeGrid/MonthGrid solid event colours with inkFor() text colour and data-past fade (T-977). Merge note: on upstream merges keep the pinned-row filter and the shortcut fallback in ExtensionActions.
