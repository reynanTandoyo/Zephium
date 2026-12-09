<!-- dossier-format: 1 -->
# DEC-062 · Fix Bitwarden chrome-extension:// tabs (Unlock account & passkey popouts) rendering blank

- kind: decision
- status: approved
- created: 2026-12-09T22:07:54+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T22:07:54+01:00 by reynan
- valid-from: 2026-12-09T22:07:54+01:00
- topic: security
- code: crates/zephium-webext-windows, crates/zephium-engine, desktop/src
- history: 2026-12-09T22:07:54+01:00 reynan via reynan-claude: created
- history: 2026-12-09T22:07:54+01:00 reynan via reynan-claude: approved

## Decision

Investigate and fix WebView2 chrome-extension:// tab creation/attachment so extension-opened tabs such as Bitwarden 'Unlock account' and passkey popouts render and function instead of showing a blank stage.

## Reason

User Windows QA (2026-12-09, batch12, media_1796850410556_0b9ad707.jpg, media_1796850421947_0a9df70c.png): clicking 'Unlock account' in Bitwarden's inline autofill menu opens chrome-extension://nngceckbapebfimnlniiiahkandclblb/... in a tab that renders completely blank (same root cause as T-650).
