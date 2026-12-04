<!-- dossier-format: 1 -->
# DEC-026 · Extra ad and tracker blocking is added to the existing built-in engine (adblock-

- kind: decision
- status: approved
- created: 2026-12-04T08:32:08+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-04T08:32:08+01:00 by reynan
- valid-from: 2026-12-04T08:32:08+01:00
- task: T-252
- topic: security
- history: 2026-12-04T08:32:08+01:00 reynan via reynan-claude: created
- history: 2026-12-04T08:32:08+01:00 reynan via reynan-claude: approved

## Decision

Extra ad and tracker blocking is added to the existing built-in engine (adblock-rust, MPL-2.0) through optional filter lists downloaded from their publishers at runtime and our own code. No code is copied from uBlock Origin or AdGuard, and no second blocker runs beside it.

## Reason

The repo is a public MPL-2.0 fork; GPL code (uBlock Origin, AdGuard) cannot be mixed into it. Lists are data fetched at runtime, which the docs already treat that way. One engine avoids double blocking and broken sites.

## Rejected

Copying uBlock Origin or AdGuard code into Zephium (GPL clash, JS extension code does not fit the Rust engine); running two blockers together (double work, breakage); changing the repo licence (most code belongs to the official project).
