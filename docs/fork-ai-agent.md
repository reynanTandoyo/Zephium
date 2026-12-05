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
