<!-- dossier-format: 1 -->
# FND-375 · Fork change: Hide for extension icons, Edge store hint, shared account rows, About without links

- kind: finding
- status: approved
- created: 2026-12-29T03:48:40+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T03:48:40+01:00 by reynan
- valid-from: 2026-12-29T03:48:40+01:00
- task: T-1481
- topic: upstream-sync
- history: 2026-12-29T03:48:40+01:00 reynan via reynan-claude: created
- history: 2026-12-29T03:48:40+01:00 reynan via reynan-claude: approved

## Observation

Extension registry entry has hidden (serde default) and the command web_extension_set_hidden; pinned and its Mac menu stay. PinnedExtensions shows enabled and not hidden, ExtensionActions lists only hidden ones, notices can carry Undo. AddressField and StoreInstallRail show 'Find in Chrome Web Store' on Edge add-on pages (store-listing.ts edgeStoreSearchUrl). features/accounts has AccountRow, AccountMark, AddAccountRow, used by the tabs Accounts, Mailboxes and Calendars. Must stay deleted: settings/components/about/AboutLinks.svelte and its test (DEC-150).

## Evidence

git diff 7009fab76..HEAD (cycle of 2026-12-29)
