<!-- dossier-format: 1 -->
# LES-012 · Run the frame production build after frame changes; check misses bundle budgets

- kind: lesson
- status: approved
- created: 2026-12-10T22:21:39+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- check: pnpm --dir frame run build (bootstrap-report.ts zephium-bootstrap-boundaries)
- check-state: owed
- task: T-708
- topic: build-release
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-10T22:21:39+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

pnpm --dir frame run check does not run the production build, so the startup request budget (24) and lazy bundle budgets are only caught by pnpm --dir frame run build. A new static import from $domain/mail into a lazy Mail component split the browser entry into 102 startup requests; keep reading-pane-only helpers in features/mail/lib.

## Valid for

frame/ changes with the Rolldown codeSplitting groups in frame/vite.frame.ts and bootstrap-report.ts as of 2026-12

## Evidence

Bisect on fix/mail-calendar-batch: main 1579a9f8d builds, b483c703e (T-731, linkTextMismatch imported from $domain/mail in ReadingPane) fails with 102 startup requests; inlining it or moving link-check to features/mail/lib builds (commit ed8e4f72e)
