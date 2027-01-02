# Fork design: Ask Zephium v2 (T-545)

Owner: fork `reynanTandoyo/Zephium`. Status: **design**; nothing here is
implemented yet. Every task of milestone T-545 follows this note and changes a
decision only through it. It builds on
[fork-ask-sessions.md](fork-ask-sessions.md) (what a saved chat holds today),
[fork-mail-ai.md](fork-mail-ai.md) (Mail as an Ask source),
[fork-ai-agent.md](fork-ai-agent.md) (the AI app stays a plain model; Zephium
owns the loop, the tools and the saved sessions),
[fork-ui-rules.md](fork-ui-rules.md) (DEC-022: the stable frame) and
[fork-cli-models.md](fork-cli-models.md) (AI apps as model backends). It keeps
DEC-008 (Mail is blocked while a private window is in front), DEC-010 (AI apps
are model backends) and DEC-027 (licence problems are solved by the agent with a
compliant plan).

Section 1 was checked by reading this checkout on 2026-12-06.

## 1. What exists today

- **One conversation** is one JSON body in the `chats` table of the profile
  database (upstream META v36, `crates/zephium-store/src/hub/chats.rs`). The id
  is at most 40 bytes, the space at most 128, the title at most 200 and the body
  at most 512 KiB (`MAX_CHAT_BODY_BYTES`). At most 200 conversations are kept
  (`MAX_CHATS`); the 201st drops the oldest.
- **Limits in the page-assist crate**: at most 160 messages per conversation
  (`MAX_MESSAGES`; older pairs are dropped), 24 blocks per reply, 24 KiB of text
  per block and 60 characters per title.
- **Model history**: the model gets only the last 10 exchanges (`MAX_HISTORY`),
  and each earlier reply is cut at 2,000 characters (`MAX_HISTORY_REPLY_CHARS`).
- **Panel**: one conversation per Space (`State.current`). At most 12
  conversations live in memory (`MAX_LIVE`); the rest are read from the store.
- **History, open, delete, rename and pin** exist. `assist_chat_meta` (fork
  database `FORK_META` v6, `assist_meta_v6.sql`) holds the AI app, the model, the
  pin and a custom title, keyed by profile and chat id.
- **Mail**: a conversation that ever held a Mail attachment runs with no tools
  for every later turn and is never saved (`page_assist/mod.rs`, T-492).
- **Page steps** (commit steps, cross-site fills, navigation, style Apply and
  Continue in Work) already wait for the person.
- **Private windows**: every ask is refused (`Fault::Private`), so nothing is
  read or saved.
- **Fork database**: the fork tables live in `fork.sqlite`. `FORK_META` runs v1
  to v7 (v7 is `mail_search_v7.sql`), and the fork connection turns foreign keys
  on in `configure` (`crates/zephium-store/src/hub/filesystem.rs`).

## 2. Decisions

**D1 Scope.** A chat belongs to the profile and is shared by every Space of
that profile. "Global" means across Spaces, never across profiles. Chats are
never synced. A private window reads and saves nothing (the existing refusal).

**D2 Storage.** New `FORK_META` v8 tables `assist_sessions`, `assist_messages`
and `assist_compactions` in `fork.sqlite`, one row per message (JSON text, at
most 1 MiB), with no count limit and no eviction. A write past a defensive bound
(10,000 sessions per profile, 200,000 messages per session) is refused visibly
and never evicts anything. A chat is removed only when the person deletes it,
uses Clear browsing data, or deletes the profile. Old `chats` rows are never
bulk-migrated: History lists them, and opening one copies it into the new tables
and then deletes the old row. Loading a session reads at most the newest 2,000
messages plus its latest checkpoint.

**D3 Display and model history.** The panel shows the newest 160 messages; older
ones stay stored and in Rust. The model receives every exchange after the latest
compaction checkpoint, so the 10-exchange cap goes. Each earlier reply is still
cut at 2,000 characters in the replay.

**D4 Tabs.** One ordered open-tab list per profile, at most 24 tabs (a 25th is
refused). The same strip shows in every Space, and each Space shows one active
chat. Closing a tab keeps the chat in History. Delete is permanent and is, with
Clear browsing data, the only way to lose a chat. At most 3 replies run at once
per profile; a fourth is refused as Busy.

**D5 Context meter and compaction.** Used = `input_tokens` of the latest model
call; before the first call the estimate is characters / 4. Limit = the smaller
of `assist.auto_compact_tokens` and 0.85 x the model's context window. The
setting defaults to 500,000 and accepts 50,000 to 2,000,000. Auto compaction
(`assist.auto_compact`, default on) runs before a turn when the estimate reaches
the limit. `/compact` and the Compact button run it on request. Compaction
summarizes the exchanges after the previous checkpoint into one checkpoint: the
summary is at most 16 KiB, is produced in rounds of at most 60 percent of the
limit, and there are at most 4 rounds. The full transcript stays in the
database. The summary is untrusted model output and is framed as data in later
prompts. The panel shows a note where a checkpoint sits. The meter's popup
names the limit as the compaction point ("Compacts at 170K") and, apart from
it, the model's whole window from the model list ("Model holds 200K"); without
a known window only the compaction point is shown.

**D6 Permission modes per tab.** Each session has `always_ask` or
`always_allow`, stored per session. A new session copies
`assist.permission_mode` (default `always_ask`). Tool risk classes: `read`,
`read_private` (Mail, Calendar, Notes, Tasks, Bookmarks, History, Downloads,
PDF), `change` (reversible), `destructive` (not reversible) and `outward`
(leaves this PC). The rules run in this order, as Rust code in `permission.rs`:

1. Source Mail and the AI app has no accepted Mail notice: ask, even for a read.
   Allow records the notice.
2. `read`: run.
3. `read_private`: run when the person already allowed that source in this chat
   or the mode is `always_allow`; otherwise ask once per source per chat.
4. `change`: run only in `always_allow` and an untainted chat; otherwise ask. A
   mail change that names its emails by `match` always asks (T-1602).
5. `destructive`: always ask.
6. `outward`: always ask, except `mail_send` runs without asking when
   `assist.auto_send_email` is on, the mode is `always_allow` and the chat is
   untainted.

**Taint.** Once any tool returned Mail text in a chat, the chat is tainted for
good, also after a reload. `always_allow` then behaves as `always_ask` for
`change` and `outward`, and the panel says so. The decision is taken in Rust at
the moment of the call from live state, so a mode switched mid-turn counts at
once. The frame only draws cards and sends Approve or Decline for a block that is
waiting. The existing page-step confirmations are not changed by the mode.

**D7 Mail tools.** `mail_search` returns headers only, at most 20 rows. `mail_read`
returns one message text cut at 24 KiB (`PAGE_ASSIST_MAX_MAIL_TEXT_BYTES`), with
control characters cleaned and the text fenced as data. Ids are bounded: the
account at most 64 bytes, the folder at most 256, the uid a number, at most 50
references per call, and no control characters. Never Bcc, raw source,
attachments or remote images. No permanent delete: trash only. A private window
in front, or `mail.enabled` off, refuses every Mail tool (DEC-008). Logs carry
categories only. The Ask AI from Mail path of fork-mail-ai.md (an attachment: no
tools, never saved) is unchanged. Mail text read through a tool is never stored:
a reply that called a Mail tool is saved as one text block
`Answer built from Mail is not saved.` plus the label-only tool blocks, and the
person's own words are kept.

**Many emails at once (T-1602).** `mail_mark_read`, `mail_flag`, `mail_move`,
`mail_archive`, `mail_trash` and `mail_junk` take `match` instead of `refs`:
`query`, `account`, `folder` and `unread_only`, in the words of `mail_search`. A
match with no words, folder or `unread_only`, or with an account alone, is
refused. Zephium finds the emails in the saved mail while it builds the card,
leaves out those that are already as asked, and takes the newest 500. The card
always asks, in every mode and for outside apps too, and shows the number,
account, folder, senders with their counts, and the newest and oldest date. The
run changes exactly that list: a new email is not touched and one that has gone
is left out. The answer says how many more match. Undo works as for `refs`. The
log holds the number only. Deleting for good and sending never take `match`.

**D8 Send.** `mail_send` has no Bcc and no attachments in v1, and at most 20
recipients. CR, LF and other control characters are refused. The preview card
shows From, To, Cc, Subject, `Attachments: none` and the body, and the arguments
shown are exactly the arguments sent. Decline sends nothing.
`assist.auto_send_email` is off by default; turning it on in Settings takes a
two-step dialog.

**D9 Tool catalogue.** Existing page tools are unchanged. The new tools:

| Tool                                                                     | Source    | Risk         | Bounds and notes                                                 |
| ------------------------------------------------------------------------ | --------- | ------------ | ---------------------------------------------------------------- |
| `list_all_tabs`                                                          | Browser   | read         | Tabs of every Space                                              |
| `focus_tab`, `close_tab`                                                 | Browser   | change       | Tab ids from `list_all_tabs`                                     |
| `bookmarks_search`                                                       | Bookmarks | read_private |                                                                  |
| `bookmark_add`                                                           | Bookmarks | change       |                                                                  |
| `bookmark_remove`                                                        | Bookmarks | change       |                                                                  |
| `history_search`                                                         | History   | read_private | Address without query or fragment; read-only                     |
| `downloads_list`                                                         | Downloads | read_private | File names only, no paths; read-only                             |
| `pdf_list_open`, `pdf_read`                                              | PDF       | read_private | Text at most 24 KiB per call; read-only in v1                    |
| `mail_search`                                                            | Mail      | read_private | Headers only, at most 20 rows                                    |
| `mail_read`                                                              | Mail      | read_private | One message, text at most 24 KiB                                 |
| `mail_open_now`                                                          | Mail      | read_private | The email open in Mail, no arguments; text at most 24 KiB        |
| `mail_mark_read`, `mail_flag`, `mail_move`, `mail_archive`, `mail_trash` | Mail      | change       | Trash only, never permanent delete                               |
| `mail_compose`                                                           | Mail      | change       | Opens an unsent compose window                                   |
| `mail_send`                                                              | Mail      | outward      | No Bcc, no attachments, at most 20 recipients (D8)               |
| `calendar_list`, `calendar_free_slots`                                   | Calendar  | read_private |                                                                  |
| `calendar_create`, `calendar_update`                                     | Calendar  | change       | No attendees, no repeating events in v1                          |
| `calendar_delete`                                                        | Calendar  | destructive  |                                                                  |
| `calendar_respond`                                                       | Calendar  | outward      | Invitation answers                                               |
| `notes_search`, `note_read`                                              | Notes     | read_private |                                                                  |
| `note_create`, `note_edit`                                               | Notes     | change       |                                                                  |
| `tasks_list`                                                             | Tasks     | read_private |                                                                  |
| `task_create`, `task_edit`, `task_complete`                              | Tasks     | change       |                                                                  |
| `settings_read`                                                          | Settings  | read         | Allowlist only (D11)                                             |
| `settings_change`                                                        | Settings  | change       | Allowlist only (D11)                                             |
| `run_sandbox_script`                                                     | Sandbox   | change       | Python sandbox (D12): script 16 KiB, stdout 32 KiB, stderr 8 KiB |

Every result is at most 24 KiB, is framed as untrusted data, and every tool
refuses unknown arguments.

**D10 Browser and PDF.** Across Spaces the assistant can list, focus and close
tabs. Reading a page stays in the Space of the message (the existing `read_page`).
History and Downloads are read-only. PDF is read-only in v1: highlight, note,
rotate, split and merge run in the frame (pdf-lib) and need a frame bridge, which
is a separate planned task (T-597).

**D11 Settings tool.** Only an explicit allowlist of non-security keys can be
read or changed: `appearance`, `ui.accent`, `ui.material`, `ui.reduce-motion`,
`ui.density`, `ui.text-size`, `ui.contrast`, `ui.theme`, `ui.font`,
`ui.font-size`, `ui.language`, `ui.time-format`, `ui.week-start`,
`ui.newtab-greeting`, `ui.newtab-clock`, `ui.newtab-clock-format`,
`ui.newtab-dim`, `ui.newtab-wordmark`, `ui.newtab-focus`, `ui.newtab-tasks`,
`tabs.new-position`, `tabs.after-close`, `tabs.close-button`, `sidebar.mode`,
`calendar.work_days`, `calendar.work_start`, `calendar.work_end`,
`calendar.default_reminder`, `focus.minutes`, `focus.breaks` and `focus.goal`.
Never `assist.*`, `ai.*`, `mail.*`, `permissions.*`, `network.*`, `privacy.*`,
`blocker.*`, `updates.*`, `notice.*`, `search.custom-url`, vault or OAuth data.
Every value goes through `zephium_core::preferences::value_allowed`.

**D12 Python sandbox.** A new fork crate `crates/zephium-sandbox`. Windows only
in v1; other systems answer `Unavailable`.

- **Confinement.** The script runs in a Windows AppContainer with no
  capabilities: no network, and no access to the person's files, the Zephium
  profile or other apps. The AppContainer sits inside a Job Object that kills on
  close, caps memory at 256 MiB, allows one active process so no child can start,
  and limits CPU time to 20 s and wall time to 15 s by default (30 s at most). The
  script has no UI access.
- **Honest limit.** Windows lets every process read the system files it grants to
  all packages (system DLLs). Nothing of the person's, of Zephium's data or of the
  network is reachable.
- **Scratch.** Each chat has a scratch folder under the app data folder: `work`
  for the script and its files, and `tmp`. It is created on the first run and
  deleted when the chat is deleted; orphans are swept at startup. Files the script
  leaves directly in `work` (at most 8, 1 MiB each, safe names) are returned as
  artifacts and stay for later runs of the same chat.
- **Python is never assumed**, never installed and never downloaded by Zephium.
  It is found without running anything: first through the PEP 514 registry
  entries (HKCU, then HKLM, the highest 3.10 or newer), then the python.org
  per-user and Program Files folders, then PATH entries that are real files. The
  Microsoft Store alias under WindowsApps, virtual environments and zero-length
  files are refused. The version comes from the `python3NN.dll` file name.
- **Private runtime.** The stdlib, `DLLs` and the DLLs of the found install
  (without site-packages, tests or tkinter) are copied once into a private runtime
  folder, together with LICENSE.txt. The AppContainer grant then touches only
  Zephium's copy, and the person's install is never changed.
- **No Python.** The tool answers `Python is not available on this computer.`,
  and Settings shows `Python was not found on this computer`. Nothing is
  downloaded.
- **Switch.** `assist.sandbox_python` is off by default. The script is shown in
  the permission card before it runs.

**D13 Streaming.** v1 streams only Claude Code (`--output-format stream-json
--include-partial-messages`). The streamed text is cosmetic; the final `result`
event stays the authority, and any parse problem falls back to the old single
answer. Antigravity streaming waits until its event shapes are recorded.

**D14 Replaces the stage tasks.** This milestone replaces the in-process tool
and approval layer planned in the stage tasks of the AI integration milestone
(T-422 to T-424, milestone T-314). The loopback tool server for external agents
stays that milestone's work.

**D15 Safe defaults the person may change.** Tools that read personal data ask
once per source in `always_ask`. Destructive and outward actions ask even in
`always_allow`. A tainted chat asks before every change. Mail answers are not
saved. `always_allow` never touches the existing page-step confirmations.

## 3. Data model

- `assist_sessions(profile_id, chat_id, space, title, created_ms, updated_ms,
tab_pos INTEGER NULL = closed, permission_mode TEXT NULL, message_count)`.
- `assist_messages(profile_id, chat_id, idx, body)`: one row per message.
- `assist_compactions(profile_id, chat_id, up_to_idx, summary, tokens,
created_ms)`: one row per checkpoint.
- The title, pin, AI app and model stay in `assist_chat_meta`.

Bounds: profile id 1 to 64 bytes; chat id 1 to 40 bytes of letters, digits and
`-`; space at most 128 bytes; title at most 200 bytes; message body at most 1 MiB;
`idx` at most 199,999; summary at most 16 KiB; `message_count` at most 200,000;
`tab_pos` 0 to 1023. Store constants: 10,000 sessions per profile, 200,000
messages per session, 24 open tabs and 2,000 messages loaded at once. Foreign keys
cascade from the session row; the store deletes by hand if a connection does not
enforce them.

## 4. Where it is built

| Layer             | Files                                                                                                          |
| ----------------- | -------------------------------------------------------------------------------------------------------------- |
| Store             | `crates/zephium-store/src/assist_sessions.rs`, `assist_sessions_v8.sql`, `fork_migrations.rs` (`FORK_META` v8) |
| Page-assist crate | `crates/zephium-page-assist/src/{conversation,context,compact,prompt}.rs`                                      |
| Service           | `crates/zephium-work-composition/src/page_assist/{permission,app_tools,app_run,session_port}.rs`               |
| Contract          | `crates/zephium-ipc/src/page_assist.rs` and the regenerated `frame/src/shared/ipc/bindings.ts`                 |
| Desktop           | `desktop/src/{assist_store,assist_v2,assist_sandbox}.rs`, `desktop/src/assist_tools/*`                         |
| Sandbox           | `crates/zephium-sandbox`                                                                                       |
| Frame             | `frame/src/features/assist`, `frame/src/features/settings`                                                     |
| AI app streaming  | `crates/zephium-cli-models/src/stream.rs`                                                                      |

## 5. Test list

- **Permission matrix**: every row of D6, the taint rule, and a mode switched
  mid-turn.
- **Forged Approve** for a block that is not waiting, or belongs to another chat
  or turn, changes nothing.
- **Private window** refuses every tool, including every Mail tool.
- **Mail send**: the preview equals the sent arguments, and Decline sends nothing.
- **Sandbox**: it cannot read a canary file, cannot connect to a loopback listener
  and cannot start a child, and it is killed at the wall-time and memory limits.
  Scratch is deleted with the chat.
- **Store**: bounds are refused, nothing is evicted, and a `Full` outcome leaves no
  partial write.
- **Mail text** never appears in a saved body.
- **Settings allowlist** refuses `assist.*`, `mail.*`, `privacy.*` and every other
  key outside D11.

## 6. Not in this milestone

PDF actions (T-597), attachments in `mail_send`, repeating events, attendees,
Antigravity streaming, a macOS or Linux sandbox, and loading older messages in the
panel.

## 7. PDF actions (planned)

Today Ask Zephium v2 only reads open PDFs (`pdf_list_open`, `pdf_read`, D10).
Editing actions — **highlight**, **note**, **rotate**, **split**, and **merge**
— live in the privileged frame (`frame/src/features/pdf/`, powered by `pdf-lib`,
see [fork-pdf-reader.md](fork-pdf-reader.md)), while tool admission and
permission rules live in Rust (`desktop/src/pdf.rs` and
`crates/zephium-work-composition/src/page_assist/permission.rs`).

### Options

- **Option A — Rust-admitted event bridge to the frame (`pdf-lib`) (Recommended):**
  1. **Admission in Rust first:** the assistant proposes a typed PDF tool call
     (`pdf_highlight`, `pdf_add_note`, `pdf_rotate`, `pdf_split`, `pdf_merge`)
     referencing an open `document_id` (never arbitrary file paths). Rust checks
     profile ownership, `private_in_front()`, taint, and D6 permission rules
     (`change` for highlight/note/rotate; `destructive` or explicit-confirm for
     split/merge if creating new files or overwriting).
  2. **Permission card before execution:** before emitting the bridge request,
     the Ask permission card shows the exact document filename, page range /
     target pages, and action summary (e.g. "Rotate pages 2–3 by 90° in
     `report.pdf`"). Nothing touches the PDF until Rust records approval.
  3. **Request / response protocol:** Rust emits a single-use correlation id
     (`zephium:pdf-action-request` with `{ request_id, document_id, action }`)
     to the main frame and waits with a bounded timeout (e.g. 15 s). The frame
     runs the `pdf-lib` operation in memory, updates the viewer state (unsaved
     dirty buffer, or hands bytes back via bounded chunked IPC for Save As), and
     answers once via `assist_pdf_action_result(request_id, outcome)`. Unknown,
     expired, or duplicate `request_id` responses are refused in Rust.
  4. **Private-window exclusion:** `desktop/src/pdf.rs` tags each open
     `document_id` with its profile and `is_private: bool`. Both
     `pdf_list_open` and every PDF action tool refuse any private `document_id`
     and refuse whenever `private_in_front()` is true.
  5. **Undo:** the frame keeps an in-memory per-document undo snapshot (bounded
     to the previous state / last N edits in `pdf-lib` before Save), so
     highlight, note, and rotate can be undone in one click from the Ask
     `ToolBlock` or viewer Undo without touching disk. Split and merge produce
     a new unsaved document / Save As dialog (never silently overwriting the
     original file on disk).
- **Option B — Pure-Rust PDF editing via `lopdf`:**
  - Keeps execution entirely in Rust with no frame bridge, avoiding UI round
    trips, **but** `lopdf` lacks high-level annotation/highlight/note layout
    helpers compared to `pdf-lib`, would duplicate the viewer's existing
    `pdf-lib` pipeline, and would still need to notify the frame to reload the
    rendered canvas.

### Recommendation

Choose **Option A (Rust-admitted frame bridge)** for highlight, note, rotate,
split, and merge: it reuses the viewer's existing `pdf-lib` code, keeps all
authorization in Rust, never overwrites files on disk without a Save/Save As
action, and gives instant visual feedback in the open PDF tab.

### Questions for the person (before splitting `T-597`)

1. Should AI PDF edits (**highlight**, **note**, **rotate**) modify only the
   open in-memory buffer (you click **Save** when ready), or auto-save back to
   disk? *(Recommended: in-memory buffer only; never auto-overwrite disk files.)*
2. Should **split** and **merge** open the native **Save As** dialog or open
   the resulting PDF as a new unsaved tab first? *(Recommended: new unsaved tab
   first so you can inspect it before saving.)*

