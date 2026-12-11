<!-- dossier-format: 1 -->
# ASM-014 · On Windows a chrome-extension page that asks for a new window (Bitwarden unlock

- kind: assumption
- status: approved
- created: 2026-12-11T10:06:23+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:06:23+01:00 by reynan
- valid-from: 2026-12-11T10:06:23+01:00
- state: open
- task: T-650
- topic: security
- history: 2026-12-11T10:06:23+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:06:23+01:00 reynan via reynan-claude: approved

## Assumption

On Windows a chrome-extension page that asks for a new window (Bitwarden unlock or passkey popout) opens as an ordinary tab, like extension options pages, not as a native popup

## Reason

Adopted native popups of extension pages rendered blank (T-650); ordinary tabs render
