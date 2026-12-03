<!-- dossier-format: 1 -->
# DEC-025 · Zephium ships a built-in Google OAuth client (the person's own registered deskto

- kind: decision
- status: approved
- created: 2026-12-03T21:44:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-03T21:44:46+01:00 by reynan
- valid-from: 2026-12-03T21:44:46+01:00
- topic: oauth
- supersedes: DEC-005
- history: 2026-12-03T21:44:46+01:00 reynan via reynan-claude: created
- history: 2026-12-03T21:44:46+01:00 reynan via reynan-claude: approved

## Decision

Zephium ships a built-in Google OAuth client (the person's own registered desktop app): the client ID is in the code, the client secret only in the git-ignored desktop/oauth-builtin.local.json read at build time; the client ID fields stay as an override

## Reason

The person wants Mail and Calendar sign-in to work like Thunderbird with one button; the fork repo is public, so the secret must not be committed.

## Rejected

Committing the client secret to the public repo: Google scans public repos for leaked secrets and may disable it.
