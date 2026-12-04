# Blocker Extension Compatibility Audit (`declarativeNetRequest`)

Owner: fork `reynanTandoyo/Zephium` (`T-254`, `T-274`).

This note records the code-level audit of whether third-party MV3 content
blocker extensions (**uBlock Origin Lite**, **AdGuard AdBlocker MV3**) are
admitted by Zephium's extension runtime.

## Code audit findings (`T-274`)

1. **Permission & manifest admission (`crates/zephium-webext`):**
   - `permissions.rs` recognizes `declarativeNetRequest` (*"Block content on
     any page"*) and `declarativeNetRequestFeedback`.
   - `prepare.rs` includes `"declarativeNetRequest"` in the supported extension
     namespace list.
2. **Windows (WebView2 / Chromium):**
   - `crates/zephium-webext/src/windows.rs` requires `manifest_version == 3`
     and file paths within `MAX_LOADABLE_PATH` (259 UTF-16 units).
   - Both **uBlock Origin Lite** and **AdGuard AdBlocker MV3** are Manifest V3
     and declare `declarativeNetRequest`.
   - When host access is narrowed to specific sites, `windows.rs::narrow_hosts`
     rewrites `declarativeNetRequest` to `declarativeNetRequestWithHostAccess`
     so Chromium enforces the narrowed site list.
   - `crates/zephium-webext-windows/fixtures/host-rules/manifest.json` already
     exercises `declarativeNetRequest` under WebView2's `AddBrowserExtension`.
3. **macOS (WebKit):**
   - `crates/zephium-webext-macos/src/compat/compat.js` shims
     `declarativeNetRequest` rule filtering and `RuleActionType` constants for
     `WKWebExtension`.

## Live Windows verification (`T-275`)

Pending manual installation test of **uBlock Origin Lite** and **AdGuard
AdBlocker MV3** from the Chrome Web Store in Zephium Custom on Windows (to
confirm `MAX_LOADABLE_PATH`, ruleset activation, and interaction with Zephium's
built-in blocker). No runtime code changes are planned unless a concrete
compatibility issue is found during `T-275`.
