# Fork live QA runner

Fork-only, Windows only (DEC-121, DEC-124). Turns a batch's live checklist
into a script that clicks and reads Zephium's interface by element name
instead of by pixel. It drives the installed **Zephium Custom**
(`%LOCALAPPDATA%\Zephium\zephium-desktop.exe`, profile
`%APPDATA%\app.zephium.custom`); it never touches the official identity,
never enters credentials and never deletes profile data.

## How it works

1. The runner closes a running installed Zephium gently, then starts it with
   `--qa-control`. Only with that flag does Zephium open the WebView2 remote
   debugging ports, on `127.0.0.1` only, and show a visible "QA control on"
   sign. A normal start never opens a port.
2. Zephium writes `%APPDATA%\app.zephium.custom\qa-control.json`
   (`{ "frame_port", "page_port", "panel_port", "pid" }`) and deletes it at exit. The runner
   waits for a fresh file whose process is alive.
3. Playwright (`frame/package.json` devDependency, `connectOverCDP`, no
   browser download) attaches lazily: `frame_port` is the main window,
   `panel_port` the panel runtime's windows (panel, float card, mini, mail),
   `page_port` is web pages. A build without `panel_port` still works, minus
   those windows. Linked worktrees have no `node_modules`, so the
   main checkout's `frame/` is used as a fallback (or set `ZEPHIUM_FRAME_DIR`).
4. Each check of the checklist runs with `ui`, `log`, `app`, `note`, `sleep`.
   The runner prints `PASS`/`FAIL` with the duration, takes a screenshot of
   every connected target on failure (`target\live-qa\<run>\`), writes
   `report.json` there, and closes Zephium at the end.

Nothing printed contains an address or a secret value: every line goes
through `lib/redact.mjs` (addresses become `<address>`, `token=`/`password=`
style values become `<hidden>`). Page addresses are used for matching only.

## Run it

```powershell
node scripts/fork/live/run.mjs scripts/fork/live/checklists/sample.mjs
```

Options: `--attach` (use the instance already started with `--qa-control`
instead of restarting), `--keep-open` (do not close Zephium at the end),
`--only <regex>` (checks whose name matches), `--list`, `--out <dir>`,
`--no-final-log-check`. Exit code 0 = all passed, 1 = a check failed, 2 = the
runner could not start (not installed, no ports, no Playwright).

Environment: `ZEPHIUM_APP` (exe path), `ZEPHIUM_QA_DIR` (profile folder),
`ZEPHIUM_LOG` (diagnostics log), `ZEPHIUM_FRAME_DIR` (frame folder with
Playwright).

From `phase run live-check`: after its smoke gate,
`scripts/fork/phase-live-check.ps1` runs the module named by the
`LIVE_CHECKLIST` environment variable, else
`scripts/fork/live/checklists/current.mjs` when it exists. A failing scripted
checklist fails the live check. Hands-on steps stay in the written checklist.

## Write a checklist

Copy `checklists/sample.mjs` to `checklists/current.mjs` (or any path) and
edit it. A module exports `checks` (and optionally `name`,
`finalLogCheck = false`):

```js
export const name = "batch 32";
export const checks = [
  {
    name: "open Settings",          // unique
    critical: true,                  // optional: skip the rest when it fails
    timeoutMs: 30_000,               // optional, default 30 s
    async run({ ui, log, app, note, sleep }) {
      // Settings is a menuitem in the Tools menu; the menu must open first.
      await ui.click({ role: "button", name: /^Tools\b/ }, { first: true });
      await ui.click({ role: "menuitem", name: /^Settings/ }, { first: true });
      await ui.expect("button:Back to browsing", { visible: true }, { first: true });
    },
  },
];
```

A check passes when `run` returns and fails when it throws. Unless disabled,
the runner adds a last check "log: session is clean".

Find the names of a screen before you write a target: list the roles and
names (or titles) it exposes, then copy one into a target. Menu rows appear
in this list only once their menu is open.

```js
const names = await ui.raw().evaluate(() =>
  [...document.querySelectorAll("button, [role]")].map((el) =>
    `${el.getAttribute("role") ?? el.tagName}:${el.getAttribute("aria-label") ?? el.title ?? el.textContent.trim()}`));
note(names.slice(0, 80).join(" | "));
```

### `ui` (interface) and `ui.page(match)` (web page)

Targets: `"radio:Mail"` (ARIA role, then accessible name), `"Some text"`,
or `{ role, name }`, `{ text }`, `{ label }`, `{ placeholder }`, `{ testId }`,
`{ css }`. Names are the strings of `frame/messages/en.json`. A target that
matches several elements is an error (Playwright strict mode): narrow it or
pass `{ first: true }` / `{ nth: 2 }`. Other options: `exact`, `timeoutMs`
(default 10 s).

| Helper | Does |
| --- | --- |
| `click(target, opts)`, `dblclick` | click the element |
| `fill(target, value, opts)` | replace the value of an input |
| `press(key, target?, opts)` | key press on the element or the page |
| `text(target, opts)` | visible text (you decide whether to print it) |
| `value`, `count`, `isVisible`, `title` | read state |
| `waitFor(target, { state })` | wait for visible / hidden / attached |
| `expect(target, what, opts)` | wait until `{ visible }`, `{ count }`, `{ text }`, `{ enabled }` or `{ checked }` holds, else fail |
| `raw()` | the Playwright `Page`, for anything else |

`ui.float()` returns the same helpers for the float card window (approval
card, QR card).

`ui.page("example")` returns the same helpers for the web page whose title or
address contains the text (`{ nth }` picks a later match).
`ui.pageTargets()` and `ui.frameWindows()` list titles only;
`ui.useFrame(titlePartOrIndex)` points `ui.*` at another Zephium window (mail,
float, mini).

### `log` (diagnostics lines of this session only)

Lines look like `ts_ms=... session=<ms>-<pid> message`; only lines written by
the pid of this run count.

- `await log.expect(pattern, { since, timeoutMs, times })`: wait for a line
  (RegExp or substring). `since` defaults to the start of the check.
- `log.absent(pattern, { since })`: fail if such a line exists.
- `log.clean({ deny, allow, strict })`: fail on a panic, any line holding an
  address (`://`) or a `deny` pattern; `strict` also fails on `error`,
  `failed`, `ok=false`, `fatal`. It also fails if the session wrote no line.
- `log.mark()`, `log.lines(since)`, `log.count(since)`.

## What stays by hand

Native dialogs (file pickers, system prompts), foreground-window checks and
anything needing credentials or 2FA are not reachable through the debugging
ports. Keep the pixel helpers for those only, and mark them as hands-on steps
in the batch checklist.

## Offline tests

`node --test scripts/fork/live/lib/*.test.mjs` covers the log parsing, redaction,
QA file contract, checklist validation and target parsing without Zephium. Pass
the glob, not the folder: `node --test scripts/fork/live/lib` fails on Windows.
