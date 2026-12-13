<!-- dossier-format: 1 -->
# FND-172 · Fork change: Windows notification-center clicks reach Zephium (T-817)

- kind: finding
- status: approved
- created: 2026-12-13T18:18:58+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T18:18:58+01:00 by reynan
- valid-from: 2026-12-13T18:18:58+01:00
- task: T-817
- topic: upstream-sync
- history: 2026-12-13T18:18:58+01:00 reynan via reynan-claude: created
- history: 2026-12-13T18:18:58+01:00 reynan via reynan-claude: approved

## Observation

What the fork changed: new fork-owned desktop/src/toast_activator.rs registers a COM toast activator (INotificationActivationCallback, LocalServer32 under HKCU, CLSID stamped on the Start menu shortcut as System.AppUserModel.ToastActivatorCLSID) so a click on a Zephium toast in the Windows notification center reaches the running app. desktop/src/focus_alerts.rs (upstream file): toasts carry a 16-hex tag on launch and every button argument (action#TAG), a shared dispatch() for in-app and center clicks, a 3 s duplicate-click guard, and install() calls toast_activator::register. desktop/src/lib.rs (upstream): one mod line. desktop/Cargo.toml: windows-core 0.61 plus four windows features. Merge note: keep the tag and dispatch path when upstream changes focus_alerts.rs.

## Evidence

Branch fix/batch17; clippy and focus_alerts/toast_activator unit tests pass on Windows. Current file list from git diff --name-status upstream/main...HEAD.
