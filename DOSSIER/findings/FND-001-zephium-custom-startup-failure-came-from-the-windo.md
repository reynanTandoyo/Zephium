<!-- dossier-format: 1 -->
# FND-001 · Zephium Custom startup failure came from the Windows storage identity allow-list

- kind: finding
- status: approved
- created: 2026-11-26T23:35:24+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:24+01:00 by reynan
- valid-from: 2026-11-26T23:35:24+01:00
- task: T-0009
- topic: build-release,vault
- code: crates/zephium-private-fs/src/platform/windows/native_storage.rs, crates/zephium-store/src/windows_work_storage.rs
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: approved

## Observation

Zephium Custom refused to start with "private filesystem path or node is unsafe" because Windows Work storage accepts only a closed list of app identities and app.zephium.custom was missing; adding NativeApplication::Custom and its mapping in WindowsWorkStorage::for_application fixed it (release launch showed the window after 784 ms).

## Evidence

T-0009 note 2026-11-13; cargo test -p zephium-store --features work-execution application_selection
