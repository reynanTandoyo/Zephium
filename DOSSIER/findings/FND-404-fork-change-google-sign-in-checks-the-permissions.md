<!-- dossier-format: 1 -->
# FND-404 · Fork change: Google sign-in checks the permissions really given

- kind: finding
- status: approved
- created: 2027-01-02T02:12:40+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T02:12:40+01:00 by reynan
- valid-from: 2027-01-02T02:12:40+01:00
- task: T-1606
- topic: upstream-sync
- history: 2027-01-02T02:12:40+01:00 reynan via reynan-claude: created
- history: 2027-01-02T02:12:40+01:00 reynan via reynan-claude: approved

## Observation

zephium-oauth reads the scope field (TokenSet::granted_scopes) and sign_in refuses with OAuthError::MissingPermission when a requested Mail or Calendar scope of Google is missing; Microsoft and answers without the field are accepted as before. Mapped in zephium-mail auth.rs, zephium-calendar provider/mod.rs and desktop/src/oauth.rs; google.rs turns 403 insufficientPermissions into Unauthorized, so the account asks for a new sign-in.

## Evidence

commits 27b7a6468, fd3f88fb2, 36668a5c3, 62ffd2a97
