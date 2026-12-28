<!-- dossier-format: 1 -->
# LES-031 · OperationOutcome Deferred means saved: only native work such as the redraw is pe

- kind: lesson
- status: draft
- created: 2026-12-27T23:08:12+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-1265
- topic: testing
- history: 2026-12-27T23:08:12+01:00 reynan via reynan-claude: created

## Statement

OperationOutcome Deferred means saved: only native work such as the redraw is pending. Interface code that waits for settle() must treat deferred like applied, and shell tests must accept both.

## Valid for

every new command that ends with mutation_result in zephium-app and its Svelte caller

## Evidence

T-1314: the Edit window showed 'Could not save' for a saved change; found by the tests of T-1300
