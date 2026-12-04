# Browser VPN Extensions in Zephium Custom

Owner: fork `reynanTandoyo/Zephium` (`T-250`, `T-258`).

Zephium Custom offers popular browser VPN extensions during setup and in
**Settings > Privacy & security**, following the same review-first model as
password managers (`docs/fork-password-managers.md`): nothing is bundled or
silently installed; clicking **Add** opens the extension's Chrome Web Store
page so you review its permissions normally.

## Platform support (`chrome.proxy`)

Browser VPN extensions route browser traffic through the `chrome.proxy`
extension API (MV3 `"permissions": ["proxy"]`).

- **Windows (WebView2 / Chromium):** `crates/zephium-webext/src/windows.rs`
  admits Manifest V3 packages that declare `"proxy"` (subject to the standard
  259-character `MAX_LOADABLE_PATH` limit). `crates/zephium-webext/src/permissions.rs`
  classifies `"proxy"` alongside `"debugger"` as all-sites access (*"Read and
  change all your data on all websites"*), shown during normal install review.
  Chromium's WebView2 extension host provides `chrome.proxy`.
- **macOS (WebKit):** `WKWebExtension` does **not** expose `chrome.proxy`
  (`crates/zephium-webext/src/limits.rs` flags `"proxy"` with *"Can't change
  proxy settings"* on macOS, and `crates/zephium-webext-macos/src/compat/compat.js`
  marks `"proxy"` unsupported). On macOS, use a system-level VPN app or
  Zephium's built-in proxy setting instead.

## Offered standalone Chrome VPN extensions

These popular VPN providers ship a standalone Manifest V3 Chrome extension
that routes browser traffic without requiring a companion desktop app:

| Provider | Chrome Web Store ID | Notes |
| --- | --- | --- |
| Proton VPN | `jplgfhpmjnbbaofldgmmachhngoikdic` | Standalone MV3 browser proxy |
| NordVPN | `fjoaledfpmneenckfbpdfhkmimnjocfa` | Standalone MV3 browser proxy |
| Surfshark | `ailoabdmgclmfmhdagmlohpjlbpffblp` | Standalone MV3 browser proxy |
| Windscribe | `hnmpcagpplmpfojmgmnngilcnanddlhb` | Standalone MV3 browser proxy |
| TunnelBear | `omdakjcmkglenbhjadbccaookpfjihpa` | Standalone MV3 browser proxy |
| Private Internet Access (PIA) | `jplnlifepflhkbkgonidnobkakhmpnmh` | Standalone MV3 browser proxy |

### Not included

- **Cloudflare WARP:** does not ship a Chrome browser extension (system-wide
  desktop client only).

## Live qualification status

Code-level admission (`manifest_version == 3`, `proxy` permission review,
Windows WebView2 `AddBrowserExtension`) is verified. Live end-to-end tunnel
qualification against each provider's account requires manual testing on
Windows.
