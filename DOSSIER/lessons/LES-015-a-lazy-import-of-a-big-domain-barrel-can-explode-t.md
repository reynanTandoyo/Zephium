<!-- dossier-format: 1 -->
# LES-015 · A lazy import of a big domain barrel can explode the browser startup graph

- kind: lesson
- status: approved
- created: 2026-12-13T00:07:14+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- check: frame/bootstrap-report.ts startup request budget and frame/bundle-budget.ts in pnpm --dir frame run build
- check-state: owed
- task: T-790
- topic: build-release
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-13T00:07:14+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

In the frame, a dynamic import() of a large domain barrel ($domain/mail, $domain/calendar) that the browser also loads lazily makes Rolldown re-split shared code into the browser startup graph (23 to 105 requests, limit 24). To keep a lazy chunk small, move the small piece it needs into its own domain entry instead of importing the barrel lazily.

## Valid for

frame production build with the codeSplitting groups in frame/vite.frame.ts (Rolldown 1.2.x)

## Evidence

Two builds of fix/batch17 with the budget errors turned into logs: static barrel import = browser startup 23, AccountsPage 149 KB; dynamic barrel import = startup 105; own entry $domain/account-password = build passes (commit e0ded75e8)
