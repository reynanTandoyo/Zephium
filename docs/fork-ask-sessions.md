# Fork design: saved Ask Zephium sessions (T-300, T-435)

Owner: fork `reynanTandoyo/Zephium`. Status: **findings and decisions**; nothing
here is implemented yet. It follows [fork-ai-agent.md](fork-ai-agent.md) (the AI
app stays a plain model, Zephium owns the session) and the person's answers
T-490 to T-492.

Everything below was checked by reading this checkout on 2026-12-05.

## 1. What is stored today

| Item                  | Where                                                                                                                                                                        | Notes                                                                                                                                                                                                                                     |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| One conversation      | `chats` table of the **profile** database, upstream migration META v36 (`crates/zephium-store/src/hub/chats.rs`)                                                             | Columns: `id` (at most 40 bytes, letters, digits and `-`), `space` (at most 128 bytes), `title` (at most 200 bytes), `updated_ms`, `body` (one JSON text, at most 512 KiB). Nothing else: no AI app, no model, no pin, no CLI session id  |
| Body                  | `PageAssistConversationV1`: `id`, `title`, `messages`, `seq` (`crates/zephium-ipc/src/page_assist.rs`)                                                                       | A person message holds its text, a suggestion and **attachments**; a reply holds its blocks, cost and fault                                                                                                                               |
| Attachments in a body | `Page { tab, host, title }`, `Element { tab, pick, label, host }`, `Selection { tab, excerpt, host }`                                                                        | The page text itself is not stored; the **selection excerpt** is text from a page. A reply that summarises a page or (later) a mail stores that summary as plain text in its blocks                                                       |
| Limits                | at most 160 messages, 24 blocks per reply, 24 KiB text per block, 60 characters per title (`crates/zephium-page-assist/src/conversation.rs`)                                 | `stored_body` keeps the newest messages when the body outgrows 512 KiB so the copy still opens on the person's turn                                                                                                                       |
| List                  | `Service::history` (`page_assist/mod.rs`) returns `PageAssistPastV1 { id, title, space, updated_ms }`, newest first, at most `MAX_CHATS` = 200                               | The 201st conversation drops the oldest in the same transaction (`save_chat`). The panel says "Zephium keeps your 200 most recent conversations" (`assist_history_retention`)                                                             |
| Open, delete, new     | `Service::open`, `delete`, `new_conversation`; commands in `desktop/src/page_assist.rs`; `HistoryView.svelte` lists rows with the title, a relative time and a delete button | At most 12 conversations live in memory (`MAX_LIVE`); the rest are read from the store on open. There is no rename, pin or search. The menu rows History, Page styles, Models, Delete conversation and Close exist (`AssistPanel.svelte`) |
| Saving                | `persist` after a change (`page_assist/mod.rs`): an empty conversation is not saved; a failed save is noted without text                                                     | Saved per profile, never synced                                                                                                                                                                                                           |
| The AI app's session  | Not kept                                                                                                                                                                     | `claude -p` runs with `--no-session-persistence`; `agy` runs the tool-less agent once per call. The history is replayed from the saved transcript through `zephium_page_assist::prompt::history` with the limits above                    |
| Private windows       | `policy::availability` returns `Private` and every ask is refused with `Fault::Private`                                                                                      | So a private window starts and saves no conversation. Already true; it needs a test (T-443)                                                                                                                                               |

## 2. Gaps against the request

1. **App and model per conversation.** Not recorded, so the list cannot show
   which AI app and model answered.
2. **Rename and pin.** Not available. A title is set from the first message
   (`stored_title`, 60 characters).
3. **Search.** Not available.
4. **Attached text kept only on request.** Today a selection excerpt (and, once
   Mail asks, any summary of a mail in a reply) is saved in the body in plain
   text. Mail itself is stored encrypted; the chat history is not.
5. **Private windows save nothing.** True by refusal; not covered by a test.
6. **Resume of the AI app's own session.** Not possible today (no session id).

## 3. Decisions

1. **Metadata in a new fork table.** `assist_chat_meta` in the app-wide
   `fork.sqlite` database (`FORK_META` v7 in
   `crates/zephium-store/src/fork_migrations.rs`, new migration file
   `assist_meta_v7.sql`), keyed by profile and chat id, with the AI app id, the
   model id, `pinned`, a custom title and, later, the CLI session id. The
   upstream `chats` table and META v36 are **not edited**, which keeps upstream
   merges clean (CLAUDE.md, fork database track). Fork tables get a new
   `FORK_META` version, shipped steps are never renumbered.
2. **Row hygiene.** A metadata row is removed with its conversation
   (`delete_chat`) and when `save_chat` drops the oldest; at most 10 pinned
   conversations per profile (the eleventh is refused); a custom title is
   trimmed to 1 to 60 characters without control characters (the same limit as
   `MAX_TITLE_CHARS`); a pinned conversation is never the one `save_chat`
   drops (it is skipped when choosing the oldest).
3. **Rename and pin** go through the Ask service in Rust (typed commands, input
   validated, refusal paths tested); the frame only projects and submits.
4. **Search is in the frame**, over the (at most 200) listed conversations,
   by title, custom title and AI app name. No new store query, no text from
   bodies is searched or sent anywhere.
5. **Continuing a conversation** stays the replay of the saved transcript
   within the existing size limits. Resuming the program's own session
   (`claude --resume`, `agy --conversation`) belongs to stage 1 of
   [fork-ai-agent.md](fork-ai-agent.md) (the id will live in the same metadata
   table) and is planned after it (T-444).
6. **Mail and page text in saved chats (T-492, T-440).** Nothing made from mail
   is saved in the history as text: a mail action stores only a plain label
   without mail text (for example the action name and the time). Selection
   excerpts and page attachments are dropped from the saved body unless the
   person turned on "keep attached text" in the Ask settings (default off, a
   preference with a Rust allow-list entry). Hosts, titles and labels (no page
   text) may stay.
7. **Private windows** save nothing and read nothing; a test proves it
   (T-443).
8. **Profiles.** Sessions belong to the profile and never sync; metadata rows
   are keyed by profile id and removed with the profile.

## 4. Test list

- Store: create, read, update and remove a metadata row; a removed
  conversation removes its row; the 11th pin is refused; a pinned row survives
  the 200-limit trim; a downgrade and fingerprint test like the other
  `FORK_META` steps.
- Service: record app and model on save; rename refuses empty, over-long and
  control characters; pin refuses past 10; `history` returns app, model, pin
  and custom title.
- Privacy: attached excerpts and mail-derived text are dropped from the saved
  body by default and kept when the setting is on; a mail action saves only a
  label; a private window saves nothing (no row, no body).
- Frame: the history list shows app and model, searches, renames, pins and
  deletes with the stable-frame rules (rects, German and Russian labels, dark
  and light, keyboard only).
