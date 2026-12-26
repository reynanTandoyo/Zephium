<!-- dossier-format: 1 -->
# LES-023 · Run cargo test for every changed crate before building the installer, not only c

- kind: lesson
- status: draft
- created: 2026-12-15T01:35:17+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: testing
- history: 2026-12-15T01:35:17+01:00 reynan via reynan-claude: created

## Statement

Run cargo test for every changed crate before building the installer, not only clippy

## Valid for

Every fix batch that ends in one installer

## Evidence

Batch 21-23: three failing tests and a shortcut clash were caught only after the first installer.
