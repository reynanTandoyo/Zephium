<!-- dossier-format: 1 -->
# FND-263 · Fork change: page runtime tells whether a page has a card field (T-1178)

- kind: finding
- status: approved
- created: 2026-12-24T19:57:32+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T19:57:32+01:00 by reynan
- valid-from: 2026-12-24T19:57:32+01:00
- task: T-1178
- topic: upstream-sync
- history: 2026-12-24T19:57:32+01:00 reynan via reynan-claude: created
- history: 2026-12-24T19:57:32+01:00 reynan via reynan-claude: approved
- history: 2026-12-24T20:25:45+01:00 reynan via reynan-claude: changed — section Observation

## Observation

The page runtime sends yes/no facts per frame and nothing else: a field with autocomplete cc-* (T-1178), a visible frame of a closed list of payment providers, and another unread frame (T-1174). The name of a secret field is checked against a closed card word list before it is redacted. The AI apps server refuses every step on payment pages. page_reader now leaves frame nodes out, so pages with an iframe in view can be read; before that the read failed, for Ask Zephium too. Edits to upstream files: crates/zephium-agentic assets semantic-runtime-v1.js (431 bytes below its size limit) and the generated semantic-runtime-cdp-v1.js and .json (node scripts/compact-semantic-runtime.mjs), src semantic_runtime.rs (pinned digest), semantic_wire.rs, semantic.rs, lib.rs; crates/zephium-engine/src/page_reader.rs. Fork-only: card_fields.rs. Merge note: after an upstream change of the runtime, reapply the facts, run the script again and update the digest.
