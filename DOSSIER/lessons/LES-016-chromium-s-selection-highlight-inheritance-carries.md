<!-- dossier-format: 1 -->
# LES-016 · Chromium's ::selection highlight inheritance carries a document-level ::selectio

- kind: lesson
- status: approved
- created: 2026-12-13T08:22:00+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-808
- topic: mail
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-13T08:22:00+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

Chromium's ::selection highlight inheritance carries a document-level ::selection style into open shadow roots; a shadow tree with its own fixed background (a white mail sheet) needs its own ::selection rule, or a theme-derived highlight can become invisible there

## Valid for

Chromium/WebView2 (highlight inheritance, Chrome 105+), shadow DOM content styled independently of the app theme

## Evidence

T-808 component test 2026-12-13: in data-theme=dark the mail body's ::selection was color(srgb 0.957 0.957 0.965 / 0.22) on #fff; selection existed (getSelection text '914367 is valid') but could not be seen
