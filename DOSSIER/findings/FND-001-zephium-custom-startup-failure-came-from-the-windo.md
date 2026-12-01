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
- tags: identity,startup,windows-storage
- related: FND-002, DEC-001, LES-001
- distinct: FND-003, FND-014, DEC-007, FND-027
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:24+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-002
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-001
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related LES-001
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-003
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-014
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct DEC-007
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-027

## Observation

Zephium Custom refused to start with "private filesystem path or node is unsafe" because Windows Work storage accepts only a closed list of app identities and app.zephium.custom was missing; adding NativeApplication::Custom and its mapping in WindowsWorkStorage::for_application fixed it (release launch showed the window after 784 ms).

## Evidence

T-0009 note 2026-11-13; cargo test -p zephium-store --features work-execution application_selection
