<!-- dossier-format: 1 -->
# LES-002 · Never add fork database steps to the upstream-owned META list: upstream adds its

- kind: lesson
- status: approved
- created: 2026-11-26T23:35:27+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- topic: database,upstream-sync
- code: crates/zephium-store/src/migrations.rs
- tags: migrations,fork-sqlite,upstream-merge
- related: DEC-006
- approved: 2026-12-07T19:27:46+01:00 by reynan
- valid-from: 2026-12-07T19:27:46+01:00
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: created
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-006
- history: 2026-12-07T19:27:46+01:00 reynan via reynan-claude: approved

## Statement

Never add fork database steps to the upstream-owned META list: upstream adds its own next number and the strict schema check then refuses profiles. Fork tables need their own track.

## Valid for

Any fork table in zephium-store while upstream keeps adding META migrations

## Evidence

Upstream META v29 (1606e7987) collided with fork v29-v32; upstream-merge-report.md 3.1; T-054
