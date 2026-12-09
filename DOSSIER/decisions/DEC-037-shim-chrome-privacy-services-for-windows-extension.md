<!-- dossier-format: 1 -->
# DEC-037 · Shim chrome.privacy.services for Windows extensions (T-652)

- kind: decision
- status: approved
- created: 2026-12-09T17:32:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T17:32:47+01:00 by reynan
- valid-from: 2026-12-09T17:32:47+01:00
- task: T-652
- topic: security
- code: crates/zephium-webext/src/windows/privacy-compat.js, crates/zephium-webext/src/windows.rs, crates/zephium-webext/src/windows/worker-compat.test.mjs, crates/zephium-engine/src/host/webext_windows.rs, crates/zephium-engine/src/host/construction.rs
- history: 2026-12-09T17:32:47+01:00 reynan via reynan-claude: created
- history: 2026-12-09T17:32:47+01:00 reynan via reynan-claude: approved

## Decision

Added privacy-compat.js to zephium-webext (prepended to observer.js and injected into Windows extension popup and chrome-extension:// tab views) implementing chrome.privacy.services.{passwordSavingEnabled,autofillEnabled,autofillAddressEnabled,autofillCreditCardEnabled} backed by chrome.storage.local.

## Reason

WebView2 omits chrome.privacy while Zephium already disables native password saving and autofill, causing Bitwarden's default password manager toggle to freeze.
