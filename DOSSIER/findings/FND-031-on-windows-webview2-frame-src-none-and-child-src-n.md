<!-- dossier-format: 1 -->
# FND-031 · On Windows WebView2, frame-src 'none' and child-src 'none' in desktop/tauri.conf

- kind: finding
- status: approved
- created: 2026-12-08T23:30:19+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-08T23:30:19+01:00 by reynan
- valid-from: 2026-12-08T23:30:19+01:00
- topic: mail
- code: frame/src/features/mail/components/ReadingPane.svelte
- history: 2026-12-08T23:30:19+01:00 reynan via reynan-claude: created
- history: 2026-12-08T23:30:19+01:00 reynan via reynan-claude: approved

## Observation

On Windows WebView2, frame-src 'none' and child-src 'none' in desktop/tauri.conf.json block about:srcdoc iframes in ReadingPane.svelte, leaving HTML email bodies blank; rendering sanitized mail HTML in an open Shadow DOM host fixes display without weakening CSP.

## Evidence

Windows batch9 QA + desktop/tauri.conf.json CSP check
