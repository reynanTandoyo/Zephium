<!-- dossier-format: 1 -->
# FND-395 · Settings shows 'Same as new tabs' for links from other apps while the small window opens

- kind: finding
- status: approved
- created: 2027-01-01T22:45:45+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-01T22:45:45+01:00 by reynan
- valid-from: 2027-01-01T22:45:45+01:00
- topic: modes
- history: 2027-01-01T22:45:45+01:00 reynan via reynan-claude: created
- history: 2027-01-01T22:45:45+01:00 reynan via reynan-claude: approved

## Observation

With nothing saved, a link from another app opens the small window (Rust default), but Settings shows Same as new tabs (interface default), and choosing that shown option saves nothing because preferences.set returns early on an equal value. Choosing another option, such as New tab at the end, does save. Upstream has the same mismatch.

## Evidence

tabs.external-position has no saved value in the installed profile (read 2027-01-01); defaults in crates/zephium-app/src/shell/tabs.rs, frame/src/domain/preferences/preferences.svelte.ts and frame/src/features/settings/lib/catalog.ts
