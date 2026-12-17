<!-- dossier-format: 1 -->
# FND-206 · A Svelte component that hides a stacked label with a local class named 'hidden'

- kind: finding
- status: approved
- created: 2026-12-17T02:15:34+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-17T02:15:34+01:00 by reynan
- valid-from: 2026-12-17T02:15:34+01:00
- task: T-1105
- topic: modes
- history: 2026-12-17T02:15:34+01:00 reynan via reynan-claude: created
- history: 2026-12-17T02:15:34+01:00 reynan via reynan-claude: approved

## Observation

A Svelte component that hides a stacked label with a local class named 'hidden' (class:hidden + .hidden { visibility: hidden }) is overridden by the global Tailwind utility .hidden { display: none }, so the hidden element drops out of layout and the control changes width (PageQrCard Copy link, Settings PreferenceSelect from T-800). Use another class name (label-off, choice-off).

## Evidence

batch 26 TEST: PageQrCard test 'keeps its size when Copy link changes its label' measured 93.6 -> 78.6 px; computed display of the hidden span was none
