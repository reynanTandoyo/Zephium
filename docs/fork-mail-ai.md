# Fork design: AI in Mail (T-297, T-445)

Owner: fork `reynanTandoyo/Zephium`. Status: **design**; nothing here is
implemented yet. Read first:

- [fork-ai-agent.md](fork-ai-agent.md): the AI app stays a plain model; Zephium
  owns the loop, the tools and the saved sessions (T-490).
- [fork-ask-in-modes.md](fork-ask-in-modes.md): the Ask panel opens in place in
  Mail (T-298).
- [fork-ask-sessions.md](fork-ask-sessions.md): what a saved conversation holds.
- DEC-008 (Mail is blocked while a private window is in front), DEC-010 (AI
  apps are model backends) and the person's answers T-491 and T-492.

Mail text is **untrusted data** everywhere in this note. It can contain
instructions aimed at the AI. Nothing from a mail is ever treated as an
instruction.

## 1. Decisions

### 1.1 The AI is the existing Ask Zephium panel

There is no new AI screen. Mail gives the Ask panel the open message, the
open conversation or the selected rows as a **new attachment kind `mail`**.

- The attachment carries **only typed ids**: `account`, `folder`, `uid` and a
  `scope` (`message`, `thread`, `selection`). It never carries text. The frame
  does not read, cut or send mail text for the AI.
- **Rust reads the mail and builds the bounded text**, only after the person
  clicks an AI action, from the ids (section 1.3).
- Where the person starts it: an **Ask AI** button in the Mail message toolbar
  and **Ask AI** rows in the message right-click menu (T-295). They open the
  same panel (in place, T-298) with a **preset prompt**: Summarize, Draft
  reply or Translate. Ask Zephium in the profile menu stays as it is (profile
  and chat only); it gives no mail unless the person starts an action from Mail.

### 1.2 First actions and what comes later

| First (this plan) | What it does                                                                                                                                            |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Summarize**     | A few short points about the open message or conversation, in the panel                                                                                 |
| **Draft reply**   | A short reply in the person's tone, shown in the panel with a **Use as reply** button that opens Mail compose with the text; the person edits and sends |
| **Translate**     | The message in the language chosen (the interface language by default)                                                                                  |

Later, each planned separately (T-457): explain, pull out tasks and calendar
events (offered, never added without a click), suggest a folder or rule, sort
and label the inbox, find mail by a plain-language question.

### 1.3 The input, built in Rust

From the ids Rust builds one bounded text and nothing else:

- **Message:** sender, subject, date and the plain text of the message, cut at
  **24 KiB** (`PAGE_ASSIST_MAX_MAIL_TEXT_BYTES`). HTML is reduced to text by
  the mail engine, never sent raw.
- **Conversation:** the above for the open message plus the **headers** (sender,
  subject, date) of the other messages, at most **20**.
- **Selection of several conversations:** their **headers only**.
- **Never sent:** remote images, attachments and their names, Bcc, raw source,
  other accounts' mail, credentials. The ids are checked again: at most 50
  references, `account` at most 64 bytes, `folder` at most 256 bytes, `uid` a
  number, no control characters.
- Control characters are cleaned and the text is fenced as data
  (`zephium_page_assist::prompt::fence` already keeps untrusted text from
  closing or opening a block) inside the data frame of the prompt, the way page
  text is framed.

### 1.4 Safety

- Mail text is untrusted data inside the data frame. The prompt says what the
  frame is and that nothing inside it is an instruction.
- **A turn with a mail attachment runs with no tools at all.** The AI can only
  write text. It never sends, deletes, moves, flags or forwards. Every change
  is a normal Mail action the person performs after reading the proposal.
- **A conversation that ever held a mail attachment keeps running with no
  tools, for every later turn**, so injected mail text cannot reach a tool on a
  follow-up question (such as "now open that link").
- The AI app is the plain model of [fork-ai-agent.md](fork-ai-agent.md): its own
  tools, MCP servers, skills and settings stay off for every call
  (`zephium-cli-models` already does this).
- Links in the AI's answer are inert text until the person opens them as
  tabs, like links in a mail.

### 1.5 Privacy and consent

- **A notice names the AI app** (for example "Send this email to Claude
  Code?") and is shown **once per session and per source (Mail)** before the
  first mail leaves the PC (T-491). Whether it was accepted is **kept in Rust**:
  a mail attach is refused with a typed fault until the person accepted it for
  that app; the frame only shows the card and posts the click, so a stale or
  hostile frame cannot skip it.
- **No mail is sent without a click on an AI action.** There is no automatic
  summary, no background reading, no suggestion that reads mail on its own.
- **Saved history holds no mail text (T-492, T-440).** A mail action saves a
  plain label (the action name and time), never the mail text or the AI's
  answer made from it; the answer stays on screen for the session.
- **Logs hold categories only**, for example
  `assist: mail_attach ok=true bytes_class=small`. Never a subject, address,
  body, uid or account name.

### 1.6 Availability

- Offered only when **AI is on** and an **AI app is installed and signed in**
  (the scan of the AI apps settings). Hidden otherwise.
- **Never in a private window.** Mail is already blocked there (DEC-008), and the
  desktop checks `private_in_front()` and `mail.enabled` again when it
  resolves the ids, so a stale button cannot read mail.
- Today the assist refuses built-in pages (`assist_refusal_not_page_help`,
  `Availability::NotWeb`). A mail attach is admitted **before** the tab and
  facts lookup and checks the AI-on and model parts of availability only, not
  the web page checks.

## 2. What each action may touch

| Action      | Reads (through Rust)            | May write                                                                                                                                           |
| ----------- | ------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| Summarize   | The message or its conversation | Nothing                                                                                                                                             |
| Draft reply | The message and its sender      | Nothing by itself. **Use as reply** puts the text in a new compose window, unsent, with the right recipient and subject; the person edits and sends |
| Translate   | The message                     | Nothing                                                                                                                                             |

None of them moves, deletes, sends, flags, labels or forwards, and none gets a
tool.

## 3. Where it is built

| Layer                      | Piece                                                                                                                                          |
| -------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| Contract                   | `crates/zephium-ipc/src/page_assist.rs`: `MailRefV1`, `MailScopeV1`, attachment `Mail` (T-446), then regenerated bindings (T-448)              |
| Admission                  | `crates/zephium-work-composition/src/page_assist/{mod,port}.rs`: a `MailPort` that returns the bounded text, the notice flag, no tools (T-447) |
| Desktop adapter            | `desktop/src/page_assist.rs` and `desktop/src/mail.rs`: resolve ids, check private window and `mail.enabled`, build the text                   |
| Frame, Mail                | `frame/src/features/mail/lib/ask-refs.ts` (T-449), `features/mail` toolbar and right-click rows (T-454, T-455), Use as reply (T-456)                 |
| Frame, hand-over and panel | `frame/src/domain/ai/ask-request.svelte.ts` (T-450), `mail-notice.svelte.ts` (T-451), `assist` panel start (T-453)                             |
| Strings                    | `frame/messages/*.json` (T-452)                                                                                                                |

## 4. Test list

- T-446: contract limits (1 to 50 references, message exactly 1, ids bounded,
  control characters refused, no text field exists).
- T-447: the mail text is built from ids only, cut at 24 KiB, fenced, headers
  only for the other thread messages (at most 20) and for selections; an
  attach is refused until the notice was accepted for that app; Private and
  Disabled look like the existing unavailable refusal; the turn and every
  later turn of that conversation run with no tools; an injection fixture in a
  mail does not change a call.
- T-448: generated types only add the mail variants.
- T-449: references contain ids and a display label only, never a body, html,
  Bcc, attachment name or remote image URL; at most 50.
- T-450: the hand-over holds ids only, take clears it, a second set replaces it.
- T-451: the notice is needed after the refusal for that app, accept clears it
  only when Rust accepted, another app is separate.
- T-452: all 13 message files have the keys.
- T-453: the panel shows the notice once, sends the preset with the mail
  attached, Cancel clears the request.
- T-454, T-455: the Ask AI button and rows appear only when AI is usable,
  disabled with no open message; each entry sets the request.
- T-456: Use as reply opens compose with the text unsent.
- Privacy: nothing mail-derived is in the saved history (T-440, T-492); a
  private window refuses; logs contain categories only (a capture test).
- Stable frame: the Mail page does not move when the panel opens over it
  (T-433).
