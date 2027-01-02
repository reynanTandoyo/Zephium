# AI tools: one shape for Ask Zephium and outside AI apps

Plan for milestone T-1279, written 2026-12-27. What the AI gets is decided in
[fork-ai-coverage.md](fork-ai-coverage.md) (DEC-137). This file says how it is built,
so each tool can be added alone. If the two differ, the coverage list wins.

## Words

- **Inner tool**: one action, such as `mail_copy`. It has its own argument check,
  card and run, and implements `AppTools` (`page_assist/app_tools.rs`). It never
  decides whether it may run.
- **Group tool**: what a model sees, such as `mail_sort`. It has one argument
  `action` that names an inner tool. A group is only a name: the call is turned into
  the inner tool before any check, so risk, card, limits, log and undo are always
  those of the inner tool.
- **Row**: `{ group, action, inner, outside }`, kept in the file of the inner tool.
  `outside` says whether outside AI apps get it too.

## Groups

`mail_find` also has the action `open`: the email open in Mail, with no arguments
(T-1611, `mail_open_now`). `mail_find` `search` (`mail_search`, T-1613, T-1614, T-1617)
takes up to 100 emails (default 10, higher limits count as 100), lists the Inbox with an
account alone or no arguments, groups rows under `account|folder` within 15 KiB
(closing lines included), optionally adds each email's known beginning on a second
indented line of up to 150 characters (`preview: true`, from memory only), and names its
allowed arguments on an unknown key.
`mail_look` `search_server` (`mail_search_server`, T-1615) gives the same rows, up to 100
a call, and its closing line gives the offset of the next call, counted from the emails
really written. It refuses a search with no words, date or flag, because it would read
the whole folder from the server.
Every mail tool that takes `refs` (`mail_read`, `mail_conversation`, `mail_sort`,
`mail_delete` and `mail_snooze`, T-1599, T-1616) declares `{account, folder, uids: [...]}`
so many emails of one folder are named in one entry; the older `{account, folder, uid}`
form and mixed lists stay accepted for outside apps, duplicates are removed, and the
limits count emails. `mail_read` (T-1616) takes either a single `account`, `folder` and
`uid` as before, or `refs` with one to five emails, sharing `MAX_RESULT_BYTES` so what
short emails leave over goes to the long ones.

| Group | Area | Offered | Kind |
| --- | --- | --- | --- |
| `mail_find` | mail | always | look |
| `mail_sort` | mail | always | change |
| `mail_write` | mail | always | change |
| `mail_send` | mail | on demand | goes out |
| `mail_look` | mail | on demand | look |
| `mail_manage` | mail | on demand | change |
| `mail_delete` | mail | on demand | always asks |
| `calendar_find` | calendar | always | look |
| `calendar_change` | calendar | always | change |
| `calendar_delete` | calendar | on demand | always asks |
| `calendar_invite` | calendar | on demand | goes out |
| `calendar_manage` | calendar | on demand | change |
| `tabs_find` | browser | always | look |
| `tabs_change` | browser | always | change |
| `saved_find` | browser | always | look |
| `saved_change` | browser | on demand | change |
| `browser_manage` | browser | on demand | change |
| `browser_delete` | browser | on demand | always asks |
| `page_tools` | browser | on demand | look |
| `personal_find` | personal | always | look |
| `personal_change` | personal | always | change |
| `app_control` | personal | on demand | change |

- One group never mixes kinds: look (`Read`, `ReadPrivate`), change (`Change`), always
  asks (`Destructive`) and goes out (`Outward`). A test fails when it does.
- One group has one `Source`, except `saved_*` and `personal_*`, because the permission
  is taken from the inner tool.
- Outside AI apps get the areas mail, calendar and browser, one connection each.
  Notes, tasks, settings, PDFs and the sandbox stay with Ask Zephium; the steps in an
  outside app's own tab (`browse_*`) stay as they are.
- Outside AI apps may search the history and list the downloads only with the person's
  permission: one choice for each app, Off, Ask me (the default) or Allowed. They only look;
  pausing or cancelling a download stays with Ask Zephium.
- `run_sandbox_script`, `pdf_*` and the page tools of Ask (`read_page`, `act` and so on)
  are not grouped.
- A group's schema leaves out what tells a model nothing: the largest number an id can have,
  and that no other key is allowed. The inner tool checks both. Actions with the same
  arguments share one entry in the description.
- "On demand": Ask starts without the group. The tool `more_tools` with an area adds that
  area's groups for the rest of the chat. Outside apps always see every group they may use.

## Rules for every inner tool

1. Files: `desktop/src/assist_tools/<family>.rs` for the tool. Work inside Mail that needs
   its private functions goes to `desktop/src/mail_ask_<family>.rs`, a child module of
   `mail.rs`. The files, their registration and their empty rows already exist (T-1281), so
   a tool task touches only its own files.
2. Copy the shape of `assist_tools/mail_org.rs`: constants, `parse_*`, `check` (gates first,
   then arguments), `tool_specs`, `preview`, `run`, tests at the end.
3. Gates first, in the preview and again in the run: private window, then feature off.
4. The schema is closed (`common::spec`); every text and list has a limit; unknown keys are
   refused with `only_keys`. A refused argument is named (`ToolRefusal::Argument`).
5. The card has a fixed name and rows with counts or names the person needs. No mail text.
6. Deleting for good is `Destructive`; what leaves the computer is `Outward`. What can be put
   back is `Change` and records how (`undo`), when the app can put it back.
7. `ToolPreview::items` is the number of things the call changes. The amount limit reads it.
8. The log gets the tool's name and ok or not. Never an argument, a name or an address.
9. When a Tauri command already does the work, move its body into a function without the
   window, let the command call that function, and call the same function from the tool.
   Its checks stay in the function, so both ways have them.
10. Tests: every argument missing, wrong and too long; a private window; the feature off; a
    good call's plan. No test needs a server.

## Opening one thing in the app

`app_open` uses only requests the app already has: a calendar day or event (the request of
a clicked reminder), a note (the launcher's request) and a settings page (the menu command).
No request opens one mail (a mail notification only shows the inboxes), so the AI has none.

## Safeguard

- Never offered: accounts, passwords, keys, sign-in, site permissions, extensions, ad
  blocker, clearing browsing data, the AI's own rights, emptying a mailbox, private windows.
- `Destructive` and `Outward` always ask, whatever the chat allows. The only exception is
  sending from a mail account the person switched on (T-1294).
- More than 50 things in one call, or more than 200 in one hour by one chat or one outside
  app, asks once and names the total.
- A mail change that names its emails by `match` instead of `refs` always asks, for outside
  apps too (T-1602; `permission::decide_call` and `checked` in `mcp_server/handler.rs`).
- In a chat of Ask Zephium that has read mail, every change asks. Outside AI apps with
  "Read and change" may sort mail without asking (DEC-112); for them the amount limit and
  undo are the guard.

## What the AI remembers in a chat

Ask Zephium keeps what its app tools found and changed in a chat, so a later message does
not look up the same accounts and folders again (T-1441). The list is `Lookups` in
`zephium-page-assist/src/lookups.rs`.

- **Only in memory.** It is never saved, and it is gone with the chat and after a restart
  of Zephium. A chat opened again from the history after that starts with an empty list.
- **What is kept:** every answer of an app tool, every change (also one that failed or was
  stopped, with how much was done), and a look that Stop cut off. A look that failed is not
  kept. Page tools (`read_page`, `act` and so on, and `page_*`) are not kept: their
  references are valid for one answer only, and the page in front changes.
- **Limits:** 40 calls, 2 KiB for each result and 16 KiB together. The oldest looks go first.
- **How the AI gets it:** as fenced data at the start of the new message, after the history,
  so the history stays the same for the provider's cache. What was read from Mail goes only
  to the AI app that read it.
- **After a change,** older looks of the same area are marked: accounts, folder names and ids
  still hold, lists and counts may have changed. An undone change says so.
- **A summary of the chat** drops the calls of the answers it covers.
- **It allows nothing.** What the chat may do or read is decided as before.

## Page elements

Tried on 2026-12-28 in the installed app with `scripts/fork/live/pages/ai-elements.html`,
through `zephium-browser` (`browse_*`) and through Ask Zephium. Both use the same engine
steps, so the results are the same. Keys, date fields, waiting, files and sliders were added
after that (T-1384, T-1385, T-1386, T-1421) and still need a try in the installed app.

| Part | Ask Zephium | Outside app | What is missing |
| --- | --- | --- | --- |
| 1 Date field | yes | yes | - |
| 2 Own calendar | yes | yes | - |
| 3 File upload | the person picks | the person picks | the field and the chosen file names are read; the AI cannot open the window, a click is refused (T-1386) |
| 4 Slider | yes | yes | - |
| 5 Drag and drop | no | no | left out, see below |
| 6 Menu on hover | no | no | left out, see below; a menu that page script opens already opens on a click |
| 7 Embedded frame | no | no | the text of a frame is not read (`SemanticFrameJoin` names one frame); left out on purpose (DEC-144) |
| 8 Content after 3 s | yes | yes | - |
| 9 Pop-up | no | no | the link is clicked, the new window cannot be read or used; left out on purpose (DEC-144) |
| 10 Link in a new tab | yes | no | an outside app is told "Done", but no tab opens (T-1455) |

How the parts that work are used:

- **Keys**: `press` in Ask, `key` in `browse_type`: Enter, Escape, arrows, Home, End, Page up
  and Page down. Enter is always the submit step.
- **Date, time and number fields**: `set` in Ask, `text` in `browse_type`: `2027-01-15`,
  `09:30` or a number.
- **Slider**: the same, with a number. The browser's own slider (`input type=range`) takes only
  a number it stores unchanged: inside its min and max and on one of its steps. Any other
  number is refused before the page sees an event. It is a fill step, so it has the checks of
  one. A slider that a page scripts itself has no such value; it takes keys.
- **Waiting**: `wait_text` and `wait_seconds` in a read, at most 15 seconds.

### Why there is no hover and no drag (T-1421)

Tried on 2026-12-28 with the same test page in a headless Chromium 156, outside Zephium:

| Way | Menu on hover | Drag and drop |
| --- | --- | --- |
| Events sent by the page script | stays closed: CSS `:hover` follows only the real pointer | not tried |
| Real mouse events (`Input.dispatchMouseEvent`) | opens, and the entries can be read | works with press, move and release |

Real mouse events would do both, but the reader of a person's tab must not send any.
`xtask/src/page_reader_boundary.rs` holds that rule: the reader has no native input, and a
person's step is one of five kinds (click, fill, select, press, scroll). Real input counts as
the person's own: a real press lets a page do what it may do only after a click by a person,
such as opening windows. The page the person is looking at would also see the pointer jump.
Only Work sends real mouse events, in its own pages. Events of the page script are no way
around it: `docs/agentic-browsing.md` forbids them as a stand-in for native input.

What a later task needs, if reynan decides to change that rule:

1. Hover first. It needs one move onto an element that was read, and no press. The rule, the
   list of kinds (`semantic_person.rs`), the mouse grammar (`agent_semantic_cdp_protocol.rs`)
   and `browse_reader.rs` change together.
2. Drag needs a press too. In a visible window Windows may start its own drag, which follows
   the person's real pointer; that was not tried. Chromium can hold it back
   (`Input.setInterceptDrags` with `Input.dispatchDragEvent`, which also worked on the test
   page), but these are two more commands in the closed list.

### Limits

- The page script has a fixed size limit (`MAX_SEMANTIC_RUNTIME_SOURCE_BYTES`, 216 KiB) and
  is nearly full. Shorten repeated code before adding to it; do not raise the limit.
- After a change of the script run `node scripts/compact-semantic-runtime.mjs` and update the
  digest in `semantic_runtime.rs`.
- Under full processor load `browse_read` can miss its 10 second limit and answers
  "unavailable"; a second try works.

## Naming accounts and folders (T-1600)

`mail_search`, `mail_read`, `mail_conversation`, the `mail_sort` and
`mail_delete` actions, `mail_label`, `mail_folders` and `mail_list` take an
account by id, address or shown name, and a folder by exact path, by
`inbox`, `sent`, `drafts`, `trash`, `archive` or `junk`, or by its name without
the path when only one folder fits. An exact path wins. Two that fit are refused
and both are named. The card shows the real account and folder. `mail_accounts`
also lists each account's saved folders. The logic is `pick_account` and
`pick_folder` in `desktop/src/assist_tools/common.rs`. Draft, attachment, later,
folder-management and rule tools still take ids and exact paths.
