<!-- dossier-format: 1 -->
# FND-155 · On the installed batch17 build GitHub's Sign in with a passkey opens Bitwarden's

- kind: finding
- status: approved
- created: 2026-12-12T22:06:51+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T22:06:51+01:00 by reynan
- valid-from: 2026-12-12T22:06:51+01:00
- task: T-796
- topic: security
- history: 2026-12-12T22:06:51+01:00 reynan via reynan-claude: created
- history: 2026-12-12T22:06:51+01:00 reynan via reynan-claude: approved

## Observation

On the installed batch17 build GitHub's Sign in with a passkey opens Bitwarden's chooser and no Windows dialog appears (T-780 works), but closing the Bitwarden tab without choosing leaves GitHub waiting forever: the popout tab reports the shared main window id, so Bitwarden never gets windows.onRemoved for its popout

## Evidence

agent QA 2026-12-12 screenshots; worker-compat.js windows.create answer (aa48b8e31)
