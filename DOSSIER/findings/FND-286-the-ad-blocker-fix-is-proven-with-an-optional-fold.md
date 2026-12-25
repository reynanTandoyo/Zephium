<!-- dossier-format: 1 -->
# FND-286 · The ad blocker fix is proven: with an 'optional' folder in blocker-official-v1 t

- kind: finding
- status: approved
- created: 2026-12-25T23:12:34+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T23:12:34+01:00 by reynan
- valid-from: 2026-12-25T23:12:34+01:00
- task: T-1195
- topic: testing
- history: 2026-12-25T23:12:34+01:00 reynan via reynan-claude: created
- history: 2026-12-25T23:12:34+01:00 reynan via reynan-claude: approved

## Observation

The ad blocker fix is proven: with an 'optional' folder in blocker-official-v1 the store opens, saves and cleans up (test the_extra_lists_folder_does_not_stop_the_store); other unknown names are still refused. The update crate's tests need --features official-https and AWS_LC_SYS_PREBUILT_NASM=1 on Windows.

## Evidence

cargo test -p zephium-blocker-update --features official-https: 38 passed, 2026-12-25
