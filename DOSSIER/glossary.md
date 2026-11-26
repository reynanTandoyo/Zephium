<!-- dossier-format: 1 -->
# Glossary of ZEPH

## META

- meaning: The ordered list of migration steps of the app-wide meta SQLite database in crates/zephium-store/src/migrations.rs; its number is the PRAGMA user_version. Upstream owns it.
- also: META v29, user_version
- history: 2026-11-26T23:36:09+01:00 reynan via reynan-claude: added

## IMAP

- meaning: Internet Message Access Protocol: how Zephium Mail reads mail on the server (async-imap over rustls).
- history: 2026-11-26T23:36:09+01:00 reynan via reynan-claude: added

## SMTP

- meaning: Simple Mail Transfer Protocol: how Zephium Mail sends mail (lettre transport over rustls).
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## AI

- meaning: Artificial intelligence; in this project the model backends behind Work and Ask Zephium.
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## CLAUDE

- meaning: CLAUDE.md: the fork rules file at the repository root; it overrides AGENTS.md.
- also: CLAUDE.md
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## CLI

- meaning: Command-line interface; here mainly the AI command-line apps (claude, agy, opencode) used as model backends.
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## PC

- meaning: The Windows 11 machine the fork is developed and used on.
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## TODO

- meaning: TODO.md: the fork task list, changed only through the todo command.
- also: TODO.md
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## upstream

- meaning: The official repository zephium-browser/Zephium; git remote upstream, fetch only.
- also: official Zephium
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## origin

- meaning: This fork reynanTandoyo/Zephium on GitHub; the only remote that may be pushed to.
- also: fork
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## Zephium Custom

- meaning: The fork build identity app.zephium.custom, built with pnpm build:custom, profile in %APPDATA%\app.zephium.custom.
- also: app.zephium.custom
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## Zephium Dev

- meaning: The development identity app.zephium.dev started by pnpm dev, with its own profile.
- also: app.zephium.dev
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## mode

- meaning: A full-window page of the browser: Browse, Work, Mail or Calendar, switched in the sidebar.
- also: modes
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## iTIP

- meaning: iCalendar Transport-Independent Interoperability Protocol: REQUEST, REPLY and CANCEL of meeting invitations; iMIP is iTIP sent by mail.
- also: iMIP
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## CalDAV

- meaning: Calendar extension of WebDAV used to read and write calendars on a server.
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## vault

- meaning: The OS credential store (Windows Credential Manager); the only place passwords and tokens are kept.
- also: Credential Manager
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## frame

- meaning: The Svelte interface in frame/, running in the privileged WebView.
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## Work

- meaning: Upstream Zephium agentic Work mode and its tool loop.
- history: 2026-11-26T23:36:10+01:00 reynan via reynan-claude: added

## IPC

- meaning: Inter-process communication: the typed Tauri commands and events between the Rust desktop host and the frame.
- history: 2026-11-26T23:36:17+01:00 reynan via reynan-claude: added

