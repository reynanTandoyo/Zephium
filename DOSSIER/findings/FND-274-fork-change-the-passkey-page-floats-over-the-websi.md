<!-- dossier-format: 1 -->
# FND-274 · Fork change: the passkey page floats over the website (T-1190)

- kind: finding
- status: approved
- created: 2026-12-25T15:36:36+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T15:36:36+01:00 by reynan
- valid-from: 2026-12-25T15:36:36+01:00
- task: T-1190
- topic: upstream-sync
- history: 2026-12-25T15:36:36+01:00 reynan via reynan-claude: created
- history: 2026-12-25T15:36:36+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: crates/zephium-app/src/shell/extension_popouts.rs (passkey_popout: singleActionPopout=vault_Fido2Popout... or route /fido2; float_passkey_popout), shell/glance.rs (open_popout_glance, popout_rects 420 x 640, Glance.popout), shell/overlay_layout.rs (bar named by the extension), frame features/glance GlanceBar (no split). Edits to files upstream also has: shell/tabs.rs open_linked_tab and close_owned_native_tab (a done page ends its Glance), crates/zephium-ipc GlanceLayout.popout with bindings, frame domain/layout. A page that cannot float (small window, private, not in front) opens as a tab as before. Limit: a passkey request from inside a link preview or mini window is not handled.
