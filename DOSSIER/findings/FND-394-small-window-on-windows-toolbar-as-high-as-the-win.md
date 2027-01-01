<!-- dossier-format: 1 -->
# FND-394 · Small window on Windows: toolbar as high as the window, so its buttons are hidden behind the page

- kind: finding
- status: approved
- created: 2027-01-01T22:17:41+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-01T22:17:41+01:00 by reynan
- valid-from: 2027-01-01T22:17:41+01:00
- task: T-1577
- topic: modes
- history: 2027-01-01T22:17:41+01:00 reynan via reynan-claude: created
- history: 2027-01-01T22:17:41+01:00 reynan via reynan-claude: approved

## Observation

On Windows the small window (mini) shows an empty top bar: .mini-toolbar has height 100% and centres its buttons, and only macOS limits the toolbar to 40 px (fit_toolbar). The buttons sit behind the page; the close button's hover and tooltip still work in the empty top right corner. Seen in reynan's picture of 2027-01-01 and found by reading the code, not yet measured in the running app. Upstream main 187420b5c has the same rule.
