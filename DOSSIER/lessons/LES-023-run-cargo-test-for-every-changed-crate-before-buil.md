<!-- dossier-format: 1 -->
# LES-023 · Run cargo test for every changed crate before building the installer, not only c

- kind: lesson
- status: approved
- created: 2026-12-15T01:35:17+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: testing
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-15T01:35:17+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

Run cargo test for every changed crate before building the installer, not only clippy

## Valid for

Every fix batch that ends in one installer

## Evidence

Batch 21-23: three failing tests and a shortcut clash were caught only after the first installer.
