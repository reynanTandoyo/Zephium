<!-- dossier-format: 1 -->
# LES-013 · MSYS GnuPG builds (Git for Windows) need POSIX --homedir paths (/c/...) and shor

- kind: lesson
- status: approved
- created: 2026-12-11T07:56:27+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-712
- topic: mail
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-11T07:56:27+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

MSYS GnuPG builds (Git for Windows) need POSIX --homedir paths (/c/...) and short ones; a C:/ path fails with "':' are not allowed in the socket name", and naming a key as FPR! forces the primary key so encryption is refused when only a subkey can encrypt

## Valid for

Running gpg/gpgsm from C:\Program Files\Git\usr\bin on Windows

## Evidence

T-712 roundtrip tests: agent start failed with C:/ homedir, -r FPR! gave Refused; both fixed in crypto/gnupg.rs
