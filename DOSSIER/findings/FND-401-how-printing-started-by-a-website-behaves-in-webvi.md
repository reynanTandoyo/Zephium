<!-- dossier-format: 1 -->
# FND-401 · How printing started by a website behaves in WebView2

- kind: finding
- status: approved
- created: 2027-01-02T00:35:53+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T00:35:53+01:00 by reynan
- valid-from: 2027-01-02T00:35:53+01:00
- task: T-1591
- topic: security
- history: 2027-01-02T00:35:53+01:00 reynan via reynan-claude: created
- history: 2027-01-02T00:35:53+01:00 reynan via reynan-claude: approved

## Observation

WebView2: the original window.print opens the print window and prints exactly the page or the same-site frame that asked; the call waits until the window closes. ExecuteScript from the host counts as a click of the person (navigator.userActivation is active afterwards), so a click rule must listen to trusted input itself. history.length is still the old value at document start.

## Evidence

Probe T-1591 with a bare WebView2 window and scripts/fork/live/pages/print.html, 2027-01-02
