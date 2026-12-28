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

| Group | Area | Offered | Kind |
| --- | --- | --- | --- |
| `mail_find` | mail | always | look |
| `mail_sort` | mail | always | change |
| `mail_write` | mail | always | change |
| `mail_send` | mail | always | goes out |
| `mail_look` | mail | on demand | look |
| `mail_manage` | mail | on demand | change |
| `mail_delete` | mail | on demand | always asks |
| `calendar_find` | calendar | always | look |
| `calendar_change` | calendar | always | change |
| `calendar_delete` | calendar | always | always asks |
| `calendar_invite` | calendar | always | goes out |
| `calendar_manage` | calendar | on demand | change |
| `tabs_find` | browser | always | look |
| `tabs_change` | browser | always | change |
| `saved_find` | browser | always | look |
| `saved_change` | browser | always | change |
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
- In a chat of Ask Zephium that has read mail, every change asks. Outside AI apps with
  "Read and change" may sort mail without asking (DEC-112); for them the amount limit and
  undo are the guard.

## Page elements

Tried on 2026-12-28 in the installed app with `scripts/fork/live/pages/ai-elements.html`,
through `zephium-browser` (`browse_*`) and through Ask Zephium. Both use the same engine
steps, so the results are the same.

| Part | Ask Zephium | Outside app | What is missing |
| --- | --- | --- | --- |
| 1 Date field | yes | yes | - |
| 2 Own calendar | yes | yes | - |
| 3 File upload | the person picks | the person picks | the field and the chosen file names are read; the AI cannot open the window, a click is refused (T-1386) |
| 4 Slider | no | no | not in the page text: `Role` (`page_assist/port.rs`) has no slider; keys for it |
| 5 Drag and drop | no | no | the card is readable as a button; `SemanticActionKind` has no drag |
| 6 Menu on hover | no | no | the entries are hidden until the pointer is there; no hover |
| 7 Embedded frame | no | no | the text of a frame is not read (`SemanticFrameJoin` names one frame) |
| 8 Content after 3 s | yes | yes | works when the caller reads again; no way to wait |
| 9 Pop-up | no | no | the link is clicked, the new window cannot be read or used |

- The engine can press keys (`SemanticActionKind::Press` with `SemanticPressKey`: Enter,
  Escape, Space, Tab, arrows), but `Verb` in `crates/zephium-page-assist/src/actions.rs` has
  no key step. A slider needs only that and a readable role.
- Mouse events go through `Input.dispatchMouseEvent`
  (`crates/zephium-engine/src/platform/agent_semantic_cdp_protocol.rs`), which hover and
  drag need too.
- Under full processor load `browse_read` can miss its 10 second limit and answers
  "unavailable"; a second try works.
