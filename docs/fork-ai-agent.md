# Fork design: reliable AI sessions and typed browser tools (T-314)

Owner: fork `reynanTandoyo/Zephium`. Status: **facts and design**, nothing is
implemented by this note. It builds on [fork-cli-models.md](fork-cli-models.md)
(DEC-010) and the person's answers T-490 and T-491.

Every statement in the Facts section is marked **checked on this PC** (I ran the
program or read the code in this checkout) or **from docs** (published
documentation or my background knowledge of a protocol, not confirmed here).

## 1. Facts

### 1.1 The programs

All help texts were read with `--help` only: no sign-in, no prompt, no network
call made on purpose. Date of the check: 2026-12-05, Windows 11.

| Program              | Version (`--version`)                   | Streaming                                                                                                                                                                        | Session id and resume                                                                                                                                                                                                                                     | MCP                                                                                                                                       | Permissions                                                                                                                                                                                                                                                                          |
| -------------------- | --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Claude Code `claude` | 2.1.336 (checked on this PC)            | `-p` with `--input-format stream-json` and `--output-format stream-json` (one JSON message per line on stdin and stdout), `--include-partial-messages`, `--replay-user-messages` | `--session-id <uuid>` picks the id, `-r/--resume <id or name>` resumes, `-c/--continue` takes the latest of the folder, `--fork-session` copies on resume, `--no-session-persistence` saves nothing (print mode only), `--bg` starts a background session | `--mcp-config <files or strings>`, `--strict-mcp-config` ignores every other server, `claude mcp add\|add-json\|list\|get\|login\|logout` | `--permission-mode acceptEdits\|auto\|bypassPermissions\|manual\|dontAsk\|plan`, `--permission-prompt-tool`, `--permission-prompts host\|none` (print mode), `--tools ""` none, `--allowedTools`, `--disallowedTools`, `--restricted`, `--setting-sources`, `--system-prompt(-file)` |
| Antigravity `agy`    | 1.5.24 (checked on this PC)             | `-p/--print` with `--input-format stream-json` (requires `--output-format stream-json`; one NDJSON message per line, one turn each), `--print-timeout`, `--json-schema`          | `--conversation <id>` (alias `-r`, `--resume`), `-c/--continue`, `agy conversations list\|clean\|compact`                                                                                                                                                 | `agy mcp add\|remove\|list\|enable\|disable`                                                                                              | `--mode accept-edits\|auto\|plan`, `--dangerously-skip-permissions`, `--sandbox`, `--settings <json or file>` (this session only, never saved), `--agent`, `agy acp`                                                                                                                 |
| OpenCode `opencode`  | not installed here (checked on this PC) | `opencode run` and `opencode serve` exist (from docs, not confirmed)                                                                                                             | not confirmed                                                                                                                                                                                                                                             | not confirmed                                                                                                                             | not confirmed                                                                                                                                                                                                                                                                        |

Further facts about `agy`:

- `agy acp` starts an **Agent Client Protocol stdio server** (checked on this PC,
  `agy acp --help`). Its flags include `--stdio` (default, JSON-RPC),
  `--process-per-session` (each session in an isolated worker process),
  `--sandbox`, `--dangerously-skip-permissions`, `--agent`, `--login`,
  `--disable-telemetry`, `--ide-mcp-port`. So Antigravity can already be driven
  as an ACP agent.
- `claude` has **no** `acp` subcommand in 2.1.336 (checked on this PC: no
  match for "acp" in `claude --help`). Zed reaches Claude Code through a
  separate adapter process (from docs); that adapter is not installed here and
  would be a third-party dependency.
- `claude` flags `--no-session-persistence` and `--tools ""` are the ones
  Zephium uses today. `--permission-prompts none` denies anything that would
  ask, so a plain model run cannot stall on a prompt (checked on this PC).
- `claude --bare` ignores the subscription login (checked on this PC, help
  text: "Anthropic auth is strictly ANTHROPIC_API_KEY ..."), which is why
  Zephium does not use it.

### 1.2 What Zephium does today

Checked on this PC by reading `crates/zephium-cli-models` and
`crates/zephium-app/src/work_lead`.

- **One process per model call.** `CliModelClient` (`client.rs`) runs the app
  once per request: the prompt on stdin, never in argv; the answer through
  `--json-schema` as `{ text, calls }`; the process tree is ended when the call
  ends, times out or is dropped (`spawn.rs`; on Windows the app enters a
  kill-on-close Job object before its first instruction, `spawn_windows.rs`).
  The environment is explicit (`INHERITED` list; API keys are not passed, so an
  app stays on the subscription), output is capped (8 MiB) and every call has a
  deadline.
- **The app is a plain model.** `claude_args` passes `-p`, `--output-format json`,
  `--no-session-persistence`, `--setting-sources ""`, `--strict-mcp-config`,
  `--tools ""`, `--disable-slash-commands`, `--permission-prompts none`,
  `--disallowedTools <every built-in>`. `agy_args` runs the tool-less agent
  with `--input-format stream-json --output-format stream-json`, `--sandbox`
  and its own `--settings`, still one process per call, with its answer
  delivered through `finish` (`client.rs`, comments on `AGY_AGENT`).
  Antigravity calls take about a minute (dossier FND-004).
- **Zephium owns the agent loop.** `work_lead` (`lead.rs`, `run.rs`) calls the
  model, receives `WorkModelPart::ToolCall` parts and runs them itself.
  Tools come from `LeadToolSet` implementations registered with one line each
  in `registry.rs` (`BlockTools`, `PersonalTools`, `ProjectTools`) plus the
  helpers for `computer` and `connection` parts. Tool arguments are model
  output and every field is validated (`tools.rs`).
- **Skills** (25 built-in under `crates/zephium-app/skills`, loaded by
  `work_lead/skills.rs`) stay exactly as they are: the person decided on
  2026-12-04 not to add, remove or hide any, and to build Mail and Calendar
  features as typed tools, not as skills.
- **Ask Zephium** (`zephium-page-assist`, `zephium-work-composition`
  `page_assist`) keeps its own saved conversations in Zephium's store (see
  [fork-ask-sessions.md](fork-ask-sessions.md)); the AI app does not keep a
  session (`--no-session-persistence`).
- **Browser execution** is the agentic stack: contexts, leases, observation,
  references, admission policy and effect verification
  ([agentic-browsing.md](agentic-browsing.md)). A human takeover invalidates the
  agent's authority and references.
- **MCP client exists.** `crates/zephium-mcp` is a bounded MCP **client** over
  the official `rmcp` SDK (stdio servers as child processes, optional
  streamable HTTP with OAuth). Every answer is capped (16 KiB per tool result,
  128 tools at most) and server text is data, never instructions.

### 1.3 Rust ecosystem (no dependency added)

Checked on this PC in `Cargo.lock` and the local registry.

- `rmcp` **3.11.0**, licence Apache-2.0 (`license` in its `Cargo.toml`), is the
  version the workspace pins. Its `server` and `transport-io` features are
  already compiled for the test fixture in `zephium-mcp`
  (`features = ["client", "server", "transport-async-rw", "transport-io"]`),
  so a typed MCP **server** needs no new crate. A streamable-HTTP server
  transport is a separate feature that is not enabled today.
- No crate for the Agent Client Protocol is in `Cargo.lock` or the registry
  (checked). One is published (from docs, Apache-2.0, not confirmed here). DEC-027
  applies: if it is not wanted, ACP is JSON-RPC 2.0 over stdio and Zephium can
  speak it directly with `serde_json`, as it already speaks the CLI JSON
  formats. No licence problem blocks either way.

### 1.4 What ACP and MCP give and cost (from docs)

|                                                                           | Gives                                                                                                                                                                                                                    | Costs                                                                                                                                                                                                                                                         |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **ACP** (client drives an agent program over stdio JSON-RPC, as Zed does) | One long-lived agent process, many sessions (`session/new`, `session/load`), streamed updates, permission requests the client answers, cancel (`session/cancel`), the client can offer its own file and terminal methods | The agent is the loop: its own tools, prompts and memory run, so Zephium's loop, skills and tools are bypassed unless the agent is given them over MCP; agent-specific behaviour and prompt-injection exposure move into the program Zephium does not control |
| **MCP** (an agent calls tools a server offers)                            | One typed tool layer any agent can call, with schemas                                                                                                                                                                    | Needs a server process or listener Zephium must authenticate and bound; every tool is an authority the agent text can drive                                                                                                                                   |
| **CLI stream-json** (`claude`, `agy`)                                     | A long-lived process fed one turn per line; no extra protocol                                                                                                                                                            | Per-program message formats; context the program keeps itself may disagree with the history Zephium replays                                                                                                                                                   |

## 2. Decision

**Zephium keeps its own agent loop, its own skills, its own saved sessions and
its own tools. The AI app stays a plain model.** This is the person's answer
to T-490 (2026-12-05): "stay a plain model as today ... the AI app is never
given Zephium tools directly. The person can change this later." It is a safe
default chosen on the person's behalf and can be reversed; section 5 says what
reversing it would take.

Reasons:

1. **Authority stays in Rust.** Zephium's loop admits every tool call through
   its own policy (confirm cards, the agentic admission policy, source-to-sink
   rules). An agent program that owns the loop decides on its own which tool
   to call and which instructions in a page or a mail to follow; Zephium would
   only see calls after the fact or through a door it opened for it.
2. **Prompt injection.** Page and mail text is untrusted data. With a plain
   model the text can at worst change the next typed proposal Zephium
   validates; with an agent program it can steer a loop Zephium cannot see.
3. **Nothing in the app's own state is trusted.** Sessions, history, rename,
   pin and delete live in Zephium's store (T-300) and can be wiped by "Delete
   conversation" and `mail_clear_cache` (T-492: nothing made from mail is saved
   in chat history).
4. **It already works** for both apps (`claude`, `agy`) with one client, and
   the person's skills decision stands.

### What the decision means for the existing design notes

Nothing in [fork-cli-models.md](fork-cli-models.md) or DEC-010 must be
reversed: both already say the app is a model, not an agent. What must be
updated there when stage 1 lands (list only; this task edits neither):

- the status line ("proposed, not implemented", FND-009) and the table of
  installed versions (claude 2.1.319 and agy 1.5.8 are old; checked here:
  2.1.336 and 1.5.24);
- the statement "one call = one CLI run" becomes "one call = one turn on a
  session process that Zephium owns", with the one-process-per-call path kept
  as the fallback;
- `--no-session-persistence` is dropped only for the kept-warm path where the
  stored session file is Zephium's (section 3.2).

### Persistent sessions: model-only, kept warm

"Sessions that do not die" is a property of **Zephium's session**, not of the
program. The program process is a cache of that session:

- **One long-lived process per conversation** where the program has a
  streaming mode that keeps it alive (checked: `claude -p --input-format
stream-json --output-format stream-json` and `agy -p --input-format
stream-json --output-format stream-json`; one message per line, one turn
  per message). Zephium sends only the **new** turns; the model's own context
  in that process carries the rest.
- The **saved transcript in Zephium's store is the source of truth.** If the
  process dies, times out, is cancelled or the PC restarts, Zephium starts a
  new process with the same session id (`claude --session-id <uuid>` then
  `--resume`; `agy --conversation <id>`) when the app's stored session still
  exists, otherwise replays the saved transcript within a size limit.
- If measurements in stage 1 show that the kept-warm process does not
  shorten a turn, or the program loses context across turns, fall back to one
  process per turn with the full replay (today's behaviour). The user-visible
  states and rules below do not change.
- The program keeps **no tools, no MCP servers, no skills, no settings files**
  in every mode (the flags in section 1.2 stay), so a warm process is still a
  plain model.

## 3. Session states and rules

### 3.1 States (shown in the Ask panel, one line, no layout shift)

`connecting` (process starting), then `ready`, then `working` (a turn is
running), then `waiting` (a Zephium confirm card is open, the person decides),
then `ready` again. `failed(reason)` with a **Retry** button is reachable from
any state, and `stopped` follows the global Stop or Close. The reasons are a
closed set, never program text: not installed, sign-in needed, rate limited,
timed out, process exited, protocol error, cancelled. The state is Rust's; the
frame projects it.

### 3.2 Rules

- **Queue.** A message sent while `working` joins a bounded queue (at most 5)
  shown above the composer; each item can be removed. The queue is in memory.
- **Cancel really stops.** Cancel ends the turn at once: first the program's
  own interrupt where it has one, then the whole process tree through the
  kill-on-close Job object (`spawn_windows.rs`; on macOS the process group).
  The next message starts a new process; the saved transcript is unchanged
  except for a marker that the turn was cancelled.
- **Heartbeat and reconnect.** While `working`, no output for 60 s counts as
  stalled (Antigravity answers in about a minute, so the limit is per app and
  measured). While `ready`, the process is checked before each turn. Failure
  restarts the process with backoff 1 s, 4 s, 15 s, at most 3 tries per turn,
  then `failed(...)` with Retry. Never an endless loop.
- **Resume after crash, restart and reboot** as above (same id, else replay).
  The id is stored with the conversation metadata (T-436), never in a log.
  The program's own session file lives where the program keeps it (outside
  Zephium's profile); "Delete conversation" asks the program to remove it
  where it can (`agy conversations clean`; for `claude` the file is removed by
  session id), and mail text is never sent into a resumable session (T-492),
  so `mail_clear_cache` cannot leave mail text there.
- **No zombies.** Every process lives in the Job object; closing the
  conversation, the Ask panel's Close, app exit and a private window opening
  end it. The app's exit path ends all session processes before the window
  closes. A test starts a fake program that ignores stdin closing and asserts
  it is gone after Stop and after the app handle drops.
- **Bounded.** Output per line 8 MiB at most (as today), turn deadline per app,
  at most 2 live session processes per profile (the oldest idle one is ended
  first), idle for 10 minutes ends a process (the saved session is kept).
- **Global Stop** exists from stage 1: one control in the Ask panel (and the
  Esc key while `working`) that cancels the turn, empties the queue and ends
  the process. It is not an optional later feature.
- **Private windows.** A private window in front means no session starts, no
  history is saved and Mail is refused (DEC-008). A running session process is
  ended when a private window opens.
- **Logs.** Categories only: state transitions, reason codes, durations. Never
  prompt text, transcript text, mail text, URLs, session ids or tokens.

## 4. The typed tool layer and the risk classes

Under the decision in section 2 the tools stay **inside Zephium**: they are
`LeadToolSet` implementations the lead loop (and Ask) calls after admission.
There is one declaration of every tool, and it carries its risk class. A local
MCP server over the same declarations is **not exposed to the AI app** while
T-490 stands; it is specified here so that it can be added without redesign
and so that the requirements are binding if the person ever changes the
decision (section 5).

### 4.1 One declaration, four risk classes

```text
ToolSpec { name, summary, schema, risk, source, undo }
risk:  Read | Change | Destructive | Outward
source (what the result is): Browser | Page | Mail | Calendar | History | Local
```

| Class           | Examples                                                                                                                                                 | Rule                                                                                              |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| **Read**        | list tabs, read the open page text through observation, list bookmarks, notes, tasks, downloads, calendar events                                         | Free once the source consent below is given. Results are capped and framed as untrusted data      |
| **Change**      | open or switch a tab, change a setting, add a bookmark, note or task, edit an event the person owns                                                      | Runs, then shows **what happened with Undo** in the panel. Auto-approve may cover this class only |
| **Destructive** | close tabs, delete bookmarks, notes or tasks, delete mail, clear data                                                                                    | Needs a visible **Approve** click; never covered by Auto-approve                                  |
| **Outward**     | send mail, answer an invitation, any navigation or request that reaches the network once the session has read private or untrusted data, forms, sign-ins | Needs a visible **Approve** click showing the exact arguments; never covered by Auto-approve      |

### 4.2 Requirements

1. **Taint.** Navigation and any tool that can reach the network are
   **Outward** once the session has read private or untrusted data (page, Mail,
   history, calendar). Before that they are **Change**. The session records a
   "tainted" flag in Rust; it never clears inside a session.
2. **Per-source consent (T-491).** Mail and history reads (and calendar) ask
   first, **once per session and per source**, naming the AI app, with no
   always-on read. The consent is Rust state, bound to the session and source;
   a stale or hostile frame cannot grant it. Nothing from Mail leaves the PC
   without that click.
3. **Approvals are enforced in Rust**, bound to the exact typed arguments,
   **single use and expiring** (2 minutes). Changing an argument invalidates
   the approval. The frame only shows the card and posts the click, as the
   Work confirm cards do today (`WorkConfirmV1`). Server-provided names and
   annotations never establish authority.
4. **Allow lists.** Per session and per site, narrower than the class: an
   allow entry names a tool and a site or source. Auto-approve is a session
   switch for the **Change** class only, off by default, visible while on.
5. **Launcher and menu commands.** `crates/zephium-core/src/commands.rs` is the
   registry. Each command id gets a risk class in one exhaustive table next to
   it; **an id not in the table is denied by default**, so a new command is
   unusable by the AI until someone classifies it. Commands that open a
   Settings page are Change; commands that end or wipe things are Destructive.
6. **One profile.** The tool layer is bound to the profile the session started
   in and refuses every call while a private window is in front (DEC-008
   covers Mail; this extends to every tool).
7. **Untrusted data.** Page, Mail, history and calendar text reach the model
   only as bounded data built by Rust (for Mail: `MailRefV1` ids, Rust cuts
   the text, T-446 and T-447), never as instructions, never written back into a
   system prompt, never executed. Control characters are cleaned and the text
   is cut at a stated limit.
8. **No secret in transit.** If the server is ever exposed (section 5): stdio
   or a named pipe is preferred over a TCP listener; the per-session token is
   random, never placed in argv or an environment variable another process can
   read, and a loopback listener checks `Host` and `Origin` and refuses
   anything else. The server speaks to exactly one session.
9. **Logs hold categories only** (tool name class, risk class, result code,
   duration), never arguments, URLs, page or mail text.
10. **Global Stop** (stage 1) also revokes every open approval and ends every
    tool call in flight.

### 4.3 Where each family comes from

| Family                                      | Existing owner to build on                                                                                                                                                    |
| ------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Tabs, navigation, page reading and clicking | `zephium-agentic` (contexts, leases, observation, admission, verification; [agentic-browsing.md](agentic-browsing.md)) through the retained-page composition in `zephium-app` |
| Settings, launcher commands                 | `zephium-core` `commands.rs` and `preferences.rs` allow-lists; execution stays in the shell                                                                                   |
| Mail, Calendar                              | `desktop/src/mail.rs`, `desktop/src/calendar.rs` through Rust ports, never the frame                                                                                          |
| History, bookmarks, notes, tasks, downloads | `zephium-store` and the existing tool IPC (`tool_*` calls)                                                                                                                    |
| PDF                                         | `desktop/src/pdf.rs`                                                                                                                                                          |
| Registration                                | one line each in `crates/zephium-app/src/work_lead/registry.rs`, like `BlockTools`                                                                                            |

## 5. If the person later lets the app be the agent

Not planned. It would mean: ACP over stdio to `agy acp` (checked: exists) and a
Claude Code adapter or direct `claude` stream-json with `--mcp-config`
pointing to the local server, with `--strict-mcp-config`, a per-session token
and every requirement of 4.2 as a precondition. Permission requests from the
program (`--permission-prompt-tool`, ACP `session/request_permission`) would
be answered by Zephium's approval cards. DEC-010 and
[fork-cli-models.md](fork-cli-models.md) would then be rewritten and the
sandbox flags revisited. No stage below depends on it.

## 6. Staged plan

Each stage ends with its tests and a note in `TODO.md` through `todo`. A later
stage does not start before the earlier one is verified. Stage tasks are split
by the planner from this section (T-421 to T-424).

### Stage 1: sessions that do not die (and the global Stop)

- **Touches:** `crates/zephium-cli-models` (a `SessionProcess` next to
  `CliModelClient`: spawn, send a turn, read events, cancel, end; `spawn.rs` and
  `spawn_windows.rs` for the Job object),
  `crates/zephium-app/src/work_models_cli.rs` (client selection: session path
  or per-turn fallback), `crates/zephium-work-composition/src/page_assist/`
  (session state, queue, Stop, private-window end),
  `crates/zephium-ipc/src/page_assist.rs` (state and reason types),
  `desktop/src/page_assist.rs` (commands, exit path), `frame/src/features/assist`
  (state line, queue, Stop, Retry).
- **Tests:** fake CLI programs for the line protocol (crash mid-turn, hang,
  ignores stdin close, garbage line, oversized line, exit code); reconnect
  with backoff bounds; cancel kills the tree; no process left after Stop and
  after dropping the handle; replay within the size limit; a private window
  ends the process; Chromium tests for the state line (no layout shift, de and
  ru).
- **Measure first:** turn time with and without a warm process for `claude` and
  `agy`, and whether context carries across turns. The fallback keeps today's
  path.

### Stage 2: the tool declarations, source consent and read-only tools

- **Touches:** a new `ToolSpec` declaration and risk table (a new fork-owned
  module in `zephium-app` `work_lead`, one line in `registry.rs`), the session
  taint flag and per-source consent in `zephium-work-composition`, read tools
  for tabs, page text, bookmarks, notes, tasks, history, calendar and Mail
  (the Mail text only through the typed reference of T-446 and T-447),
  `zephium-core` `commands.rs` risk table with deny-by-default, the frame
  consent card.
- **Tests:** every tool has a class (an exhaustive test over the registry);
  an unclassified command is denied; consent is asked once per session and
  source and cannot be skipped from the frame; results are capped and framed as
  data; a private window refuses every call; an injection fixture in a page
  and in a mail does not change a tool call.

### Stage 3: change tools with Undo and Auto-approve

- **Touches:** change tools (open or switch tab, settings, bookmark, note,
  task, own events), an Undo record per change in Rust, the "what happened"
  card, per-session and per-site allow lists, the Auto-approve switch for the
  Change class only.
- **Tests:** every change tool produces an Undo that restores the state;
  Auto-approve never covers Destructive or Outward; allow lists narrow, never
  widen; taint turns navigation into Outward.

### Stage 4: destructive and outward-facing tools with approval

- **Touches:** destructive and outward tools (close tabs, delete items, send
  mail, answer an invitation, tainted navigation, downloads, forms), the
  approval cards bound to exact arguments, single use and expiring, wired to
  the existing confirm path (`WorkConfirmV1`).
- **Tests:** an approval for A cannot run B; an expired or reused approval is
  refused; Stop revokes approvals; sending never happens without a click; logs
  contain categories only (a log-capture test).

## 7. Open points for the person

- The warm-process path depends on stage 1 measurements; if it does not help,
  one process per turn stays. No decision needed unless it does help and costs
  context fidelity.
- Changing T-490 (letting the app be the agent) is a new decision with its own
  design review; it is not part of any stage above.
