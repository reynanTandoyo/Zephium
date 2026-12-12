<!-- dossier-format: 1 -->
# DEC-082 · On Windows, Zephium never opens the Windows 'Choose a passkey' dialog; passkeys

- kind: decision
- status: approved
- created: 2026-12-12T13:02:59+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T13:02:59+01:00 by reynan
- valid-from: 2026-12-12T13:02:59+01:00
- task: T-780
- topic: security
- history: 2026-12-12T13:02:59+01:00 reynan via reynan-claude: created
- history: 2026-12-12T13:02:59+01:00 reynan via reynan-claude: approved

## Decision

On Windows, Zephium never opens the Windows 'Choose a passkey' dialog; passkeys go through the password manager extension

## Reason

reynan 2026-12-12: the Windows dialog appeared when the Bitwarden passkey popout was closed, could not be dismissed by anything but a person and locked Zephium; reynan keeps passkeys in the password manager.
