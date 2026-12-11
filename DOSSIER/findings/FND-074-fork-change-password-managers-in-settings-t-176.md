<!-- dossier-format: 1 -->
# FND-074 · Fork change: Password managers in Settings (T-176)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-176
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Password managers in Settings (T-176)

`frame/src/features/settings/components/PasswordManagerGroup.svelte` (installed managers with switch, Options and two-click Remove through the `webext` domain; Add opens the manager's Chrome Web Store page in a new tab through `browserOpenUrl` and closes Settings; nothing is installed without the normal review) and its test; `settings_passwords_*` keys in `frame/messages/*.json`. One-line edit to upstream `sections/PrivacyPage.svelte` (import and `<PasswordManagerGroup />` before `<PasskeysGroup />`)

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
