<!-- dossier-format: 1 -->
# FND-118 · Fork change: Mail in its own window (T-714)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-714
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Mail in its own window (T-714)

`desktop/src/mail_window.rs` (windows labelled `mailwin-<n>`, at most 8; `mail_pop_out` from the main window (refused while `mail.enabled` is off, while the private window is in front, for a malformed request, at most 4 MiB, fields at most 16 KiB, 100 references), `mail_window_request` (the window takes its request once) and `mail_window_ready` (shown only then); `MailWindowRequestV1` `message`/`compose`, `MailWindowComposeV1`; privileged window from `PRIVILEGED_BOOTSTRAP_URL`, hardened like the other privileged windows, request dropped when the window is destroyed), `desktop/capabilities/mail-window.json` (`mailwin-*`, close only). Frame: `mail-window.html`, `src/entries/mail-window.ts`, `src/styles/mail-window.css`, `src/app/mail-window/MailWindowApp.svelte`, `features/mail/components/MailWindow.svelte` (its own `MailStore`; a sent message closes the window), `loadMailWindow` in `features/mail/index.ts`; `ComposeSession.movable`/`handOff`/`resume` (a message with attachments stays), `MailStore.resumeCompose`/`openMessage`/`releaseCompose`; an Open in a new window button in `ComposePane.svelte` and `ReadingPane.svelte` (`onpopout`), wired in `MailPage.svelte`; 5 `mail_pop_out*`/`mail_window_*` messages; test `MailWindow.component.test.ts`. The page is its own Vite build (`vite.mail-window.config.ts`, budget key `mail-window` in `bundle-budgets.json`), so the browser startup graph stays within 24 requests. Edits to upstream files: `desktop/src/lib.rs` (`mod mail_window;`, three commands, `CallerPolicy::MailWindow`/`MainOrMail`/`BothOrMail` with mail windows in `AnyChrome`, `browser_open_url` admits them, `emit_ui_command` reaches them, `mail_window::install`, the HTML/CSS contract test and a policy test), `desktop/src/mail.rs` (`gate` admits mail windows, `emit` reaches them, `enabled` is `pub(crate)`), `desktop/src/frame_sources.rs` (`MAIL_WINDOW_HTML`), `frame/package.json` (`build` and budget scripts run the third build), `frame/vite.frame.ts` (optimizeDeps entry), `frame/vite.config.ts` (comment), `frame/bootstrap-report.ts` (`Page` type), regenerated `bindings.ts`. Calendar invitation and PDF preview commands are not admitted in a mail window, so those parts are not available there

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
