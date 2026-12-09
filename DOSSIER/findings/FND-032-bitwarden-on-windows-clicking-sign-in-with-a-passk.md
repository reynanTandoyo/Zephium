<!-- dossier-format: 1 -->
# FND-032 · Bitwarden on Windows: clicking Sign in with a passkey on GitHub opens a chrome-e

- kind: finding
- status: approved
- created: 2026-12-08T23:30:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-08T23:30:26+01:00 by reynan
- valid-from: 2026-12-08T23:30:26+01:00
- task: T-650
- topic: security,testing
- history: 2026-12-08T23:30:26+01:00 reynan via reynan-claude: created
- history: 2026-12-08T23:30:26+01:00 reynan via reynan-claude: approved

## Observation

Bitwarden on Windows: clicking Sign in with a passkey on GitHub opens a chrome-extension://nngceckbapebfimnlniiiahkandclblb/... tab that renders a blank dark-navy rectangle; inline autofill suggestions on form fields also do not appear even when enabled (T-651), and toggling Make Bitwarden your default password manager freezes/crashes Zephium (T-652).

## Evidence

Windows batch9 QA (GitHub passkey login screenshot)
