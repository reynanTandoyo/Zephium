<!-- dossier-format: 1 -->
# DEC-038 · Admit use_dynamic_url extension child frames on Windows (T-651)

- kind: decision
- status: approved
- created: 2026-12-09T18:16:50+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T18:16:50+01:00 by reynan
- valid-from: 2026-12-09T18:16:50+01:00
- task: T-651
- topic: security
- code: crates/zephium-core/src/navigation.rs, crates/zephium-engine/src/host/permits.rs, crates/zephium-engine/src/platform/windows/mod.rs
- history: 2026-12-09T18:16:50+01:00 reynan via reynan-claude: created
- history: 2026-12-09T18:16:50+01:00 reynan via reynan-claude: approved

## Decision

Added is_dynamic_extension_frame_url in zephium-core and updated ExtensionFrames/allows_extension_frame to admit chrome-extension://<uuid>/ child frames when the profile has at least one granted extension.

## Reason

Bitwarden uses web_accessible_resources with use_dynamic_url: true, resolving overlay/ iframes to a per-session UUID host that extension_document_id rejected
