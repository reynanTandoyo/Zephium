<!-- dossier-format: 1 -->
# FND-169 · A new site's first camera request gets no prompt; sites already allowed still get the camera

- kind: finding
- status: approved
- created: 2026-12-13T09:24:21+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T09:24:21+01:00 by reynan
- valid-from: 2026-12-13T09:24:21+01:00
- task: T-810
- topic: security
- history: 2026-12-13T09:24:21+01:00 reynan via reynan-claude: created
- history: 2026-12-13T09:24:21+01:00 reynan via reynan-claude: approved
- history: 2026-12-13T09:44:58+01:00 reynan via reynan-claude: changed — section Resolution

## Observation

2026-12-13, installed Zephium Custom built from bb261d027 + T-809 fix, Windows 11: webrtc.github.io getUserMedia sample, Open camera clicked with the real mouse while Zephium was in front: no Zephium prompt, no page error, no picture; same with the site's camera set to Automatic and after reload. No grant stored for the site. Teams (already allowed) shows its camera preview, the red capture badge and the capture menu. The same sample prompted and worked on 2026-12-12. Cause not found yet; release builds have no DevTools, so the page console could not be read.

## Resolution

Not a bug (2026-12-13): the prompt is WebView2's own popup window, invisible to the Orca window screenshot; a full-screen capture showed it (Block/Allow), and Block gave NotAllowedError. T-810 dropped.
