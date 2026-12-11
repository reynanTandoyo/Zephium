<!-- dossier-format: 1 -->
# FND-042 · OpenPGP/S/MIME go through the system GnuPG, not a Rust crate

- kind: finding
- status: approved
- created: 2026-12-11T06:02:32+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T06:02:32+01:00 by reynan
- valid-from: 2026-12-11T06:02:32+01:00
- task: T-712
- topic: mail,security
- history: 2026-12-11T06:02:32+01:00 reynan via reynan-claude: created
- history: 2026-12-11T06:02:32+01:00 reynan via reynan-claude: approved

## Observation

In-process OpenPGP is blocked by policy: Sequoia is LGPL (deny.toml allows no LGPL) and rpgp (pgp crate) needs the rsa crate with RUSTSEC-2023-0071 (Marvin), which would need an advisory ignore. GnuPG works from Zephium: Git for Windows ships gpg 2.4.5 and gpgsm (MSYS builds, which need POSIX /c/... paths for --homedir; a C:/ path breaks the agent socket). Round trips of sign+encrypt/decrypt (gpg) and sign/verify/encrypt/decrypt (gpgsm, self-signed cert in trustlist) passed with a temporary home. T-712 therefore drives gpg/gpgsm as child processes (as KMail/Mutt/Evolution do), no new crates.

## Evidence

deny.toml [licenses] allow list; manual gpg/gpgsm runs on this Windows host 2026-12-11
