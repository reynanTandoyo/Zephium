<!-- dossier-format: 1 -->
# DEC-063 · Fix native extension worker hang/crash after Bitwarden chrome-extension:// tab

- kind: decision
- status: approved
- created: 2026-12-09T22:08:44+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T22:08:44+01:00 by reynan
- valid-from: 2026-12-09T22:08:44+01:00
- topic: security
- code: crates/zephium-webext-windows, crates/zephium-webext, desktop/src
- history: 2026-12-09T22:08:44+01:00 reynan via reynan-claude: created
- history: 2026-12-09T22:08:44+01:00 reynan via reynan-claude: approved

## Decision

Prevent the Windows WebView2 native extension worker from hanging/timing out when an extension opens a chrome-extension:// tab (e.g. Bitwarden Unlock account / passkey popout), and ensure clean shutdown without forcing process exit.

## Reason

User Windows QA (2026-12-09, batch12): zephium.log captured 'extensions: native toolbar action refresh failed', 'extensions: retirement could not disable its native worker: Native extension operation timed out.', and 'shutdown: clean completion was not proven; exiting unsuccessfully' right after Bitwarden opened a chrome-extension:// tab.
