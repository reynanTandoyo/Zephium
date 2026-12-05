# Mail and Calendar performance timing report (T-400)

This report records the measured timings from the local test harness before and after the cached folder-switch and non-blocking calendar-read changes (`T-312`). All figures come from the automated Rust and Chromium tests on Windows 11, not from a live Gmail server.

## How to measure

- **Diagnostics log (desktop):**
  - `mail_folders`, `mail_sync`, `mail_messages`, `mail_cached_messages`, `mail_message`, and `mail_search` write `mail: command=<name> ok=<bool> ms=<elapsed>` (`desktop/src/mail.rs`, `T-392`).
  - `mail_messages` writes `mail: phase connect=<ms>ms select=<ms>ms fetch=<ms>ms reused=<bool>` (`desktop/src/mail.rs`, `T-464`).
  - `calendar_events` writes `calendar: command=events ok=<bool> ms=<elapsed>` (`desktop/src/calendar.rs`, `T-399`).
- **Automated tests:**
  - `cargo test -p zephium-mail --locked --test phase_timings` (40 ms fake IMAP latency, proves session reuse)
  - `cargo test -p zephium-mail --locked --test perf_budget -- --nocapture` (20 ms fake IMAP latency, 50 folders, 500 messages)
  - `pnpm --dir frame exec vitest run --project unit src/domain/mail/tests/mail-perf.test.ts` (10,000-row threading and 500 KB HTML sanitisation)
  - `pnpm --dir frame exec vitest run --project component src/features/mail/tests/FolderSwitchSpeed.component.test.ts` (cached paint + live refresh geometry)

## Before and after

| Measurement                                                                | Before                                                       | After                                                                                                                                                 | Source                                          |
| -------------------------------------------------------------------------- | ------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- |
| Folder switch to first painted rows (300 ms delayed live IMAP mock)        | Waited for live `mail_messages` (~300 ms+)                   | Cached rows painted immediately via `mail_cached_messages` (< 100 ms; full test 298 ms), live refresh swaps in with 0 px row rect or `scrollTop` jump | `FolderSwitchSpeed.component.test.ts` (`T-396`) |
| Cold header read (40 ms fake IMAP latency)                                 | Unmeasured                                                   | `connect_ms > 0`, `select_ms > 0`, `fetch_ms > 0`, `reused = false`, `connections = 1`                                                                | `phase_timings.rs` (`T-393`)                    |
| Warm header read on same account (40 ms fake IMAP latency)                 | Unproven                                                     | `connect_ms = 0`, `reused = true`, `connections = 1` (single reused IMAP connection per account)                                                      | `phase_timings.rs` (`T-393`)                    |
| 50-folder Gmail-like `LIST` + `STATUS` baseline (20 ms fake IMAP latency)  | 53 commands, 1670 ms                                         | Ceiling `FOLDER_LIST_MAX_COMMANDS = 60` established for `T-313`                                                                                       | `perf_budget.rs` (`T-495`)                      |
| 500-message folder header page (capped at `MAX_PAGE = 200`, 20 ms latency) | 72 ms (`connect = 86 ms`, `select = 31 ms`, `fetch = 41 ms`) | Recorded as baseline for `T-313`                                                                                                                      | `perf_budget.rs` (`T-495`)                      |
| `buildThreads(10,000)` + `sanitizeMailHtml(500 KB)`                        | Unmeasured                                                   | Both pass within `MAIL_PERF_BUDGETS` (370 ms combined)                                                                                                | `mail-perf.test.ts` (`T-401`)                   |
| `calendar_events` on async runtime                                         | Synchronous on async worker thread                           | Runs on `tokio::task::spawn_blocking`; concurrent async task yields in < 50 ms during 120 ms blocking read                                            | `desktop/src/calendar.rs` (`T-399`)             |

## Connection reuse

`MailEngine` keeps one persistent `ImapSession` per account slot (`crates/zephium-mail/src/engine.rs`). Commands for the same account are serialised on that slot and reuse the existing TCP/TLS/IMAP session (`reused = true`, `connect_ms = 0`, `connections() == 1`), reconnecting only when the stream drops or is poisoned.

## Still open (tracked in `T-313`)

- Prefetching likely folders (`T-397`, `T-398`)
- Reducing 50-folder `LIST` + `STATUS` round trips (Gmail label handling)
- Local SQLite search index before server search (`T-413`)
- Lazy body and attachment fetch plan (`T-417`)
- Native Windows/macOS live-server timing checks
