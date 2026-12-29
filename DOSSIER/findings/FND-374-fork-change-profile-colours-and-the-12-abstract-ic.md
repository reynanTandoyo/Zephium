<!-- dossier-format: 1 -->
# FND-374 · Fork change: profile colours and the 12 abstract icons (T-1458, T-1553)

- kind: finding
- status: approved
- created: 2026-12-29T03:48:40+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T03:48:40+01:00 by reynan
- valid-from: 2026-12-29T03:48:40+01:00
- task: T-1458
- topic: upstream-sync
- history: 2026-12-29T03:48:40+01:00 reynan via reynan-claude: created
- history: 2026-12-29T03:48:40+01:00 reynan via reynan-claude: approved

## Observation

ProfileAvatar has tint: Option<u32>; it is stored in the meta table settings under profile.tint.<id> without a migration (LES-002) and is not counted against the limit of 128 settings (hub/settings.rs). PROFILE_AVATAR_SYMBOLS is 28: 0-15 are upstream's old icons, drawn as letters now, 16-27 the new ones (ProfileIcon.svelte from docs/fork-profile-icons.svg). Upstream's old icon list must stay removed (DEC-146). AvatarPicker uses Zephium's SwatchPicker.

## Evidence

git diff 7009fab76..HEAD (cycle of 2026-12-29)
