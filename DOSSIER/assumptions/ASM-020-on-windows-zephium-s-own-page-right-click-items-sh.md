<!-- dossier-format: 1 -->
# ASM-020 · On Windows, Zephium's own page right-click items show no shortcut at all, becaus

- kind: assumption
- status: approved
- created: 2026-12-16T21:38:08+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-16T21:38:08+01:00 by reynan
- valid-from: 2026-12-16T21:38:08+01:00
- state: open
- task: T-1103
- topic: modes
- settle-by: reynan's reaction in the T-1113 live check
- history: 2026-12-16T21:38:08+01:00 reynan via reynan-claude: created
- history: 2026-12-16T21:38:08+01:00 reynan via reynan-claude: approved

## Assumption

On Windows, Zephium's own page right-click items show no shortcut at all, because WebView2 gives custom items no shortcut column (ShortcutKeyDescription is read-only); macOS keeps its native shortcuts.

## Reason

Only a self-drawn replacement of the whole WebView2 menu could right-align them, a much bigger change with a different look.

## Affects

T-1103
