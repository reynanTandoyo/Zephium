<!-- dossier-format: 1 -->
# FND-168 · Closing Zephium is unclean every time because extension workers are switched off after their view is closed

- kind: finding
- status: approved
- created: 2026-12-13T08:48:45+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T08:48:45+01:00 by reynan
- valid-from: 2026-12-13T08:48:45+01:00
- task: T-809
- topic: security
- history: 2026-12-13T08:48:45+01:00 reynan via reynan-claude: created
- history: 2026-12-13T08:48:45+01:00 reynan via reynan-claude: approved

## Observation

Every close since 2026-12-09 logged 'shutdown: native cleanup did not acknowledge cleanly' (native=false), so each start showed 'Old browsing data is still on this computer'. Reproduced 2026-12-13 on 1.0.5 (699c2b7bc): zephium.log shows 'extensions: retirement could not disable its native worker: Catastrophic failure (0x8000FFFF)' twice, then 'WebView2 full process-group shutdown could not be proven'. Cause: T-689 (d41e19239) moved close_extension_view before native::enable(false) in forget_windows_extensions; disabling a BrowserExtension after its view is closed fails with E_UNEXPECTED and marks the profile unverifiable. Fix: restore upstream's order (disable, then close). The shutdown reason is only in zephium.log (stderr), which the next start overwrites.
