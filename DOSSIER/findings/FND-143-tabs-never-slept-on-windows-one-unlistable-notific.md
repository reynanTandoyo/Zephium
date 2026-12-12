<!-- dossier-format: 1 -->
# FND-143 · Tabs never slept on Windows: one unlistable notification entry made the sleep gate's permission read unreadable

- kind: finding
- status: approved
- created: 2026-12-12T02:49:59+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T02:49:59+01:00 by reynan
- valid-from: 2026-12-12T02:49:59+01:00
- task: T-772
- topic: modes
- history: 2026-12-12T02:49:59+01:00 reynan via reynan-claude: created
- history: 2026-12-12T02:49:59+01:00 reynan via reynan-claude: approved

## Observation

On the installed batch16 build (2026-12-12, Win11), with Sleep after = 5 min, no hidden tab ever slept. The new diagnostics logged 'site-permissions: snapshot unreadable (unlisted entry of known kind 4)' then 'sleep: notification permissions unreadable; pages stay awake'. Kind 4 is COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS. The complete snapshot read (crates/zephium-engine/src/host/site_permissions.rs) failed as a whole when one known-kind entry could not be listed (origin not a page origin, most likely an extension's chrome-extension:// notification grant, or a state that is neither allow nor deny), and the shell keeps every page of a profile awake while that read is unreadable (view_lifecycle.rs keeps_awake). Unit tests missed it: the test shell turns the gate off and the fake engine answers an empty list.

## Evidence

zephium.log of session 1797040049244-6428; fix: such entries are left out (could_name_a_page), safe because a page's origin is read with the same PageOrigin::from_url and a page without one stays awake.
