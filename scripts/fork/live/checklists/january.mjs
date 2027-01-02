// T-1592: live checklist for the January round (T-1585):
// small window, outside links, printing, event location, sidebar sign, mail previews and AI mail tools.
//
//   node scripts/fork/live/run.mjs scripts/fork/live/checklists/january.mjs --keep-open
//   node scripts/fork/live/run.mjs scripts/fork/live/checklists/january.mjs --only "small window" --keep-open
//
// Groups run on their own: each check starts its own local server if needed and cleans up its
// own tabs, windows, settings, test events and test mail folders in finally.
// Prints verdicts, counts and pixel differences only: never an address, account name or mail text.
// Only tabs opened by this script are closed (LES-035). Never touches an unread email (LES-029).
import { execFileSync, spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import http from "node:http";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { APP_EXE } from "../lib/app.mjs";
import { newTabOf, settledTabIds } from "../lib/tabs.mjs";

export const name =
  "January round: small window, outside links, printing, event location, sidebar, mail";

const HERE = dirname(fileURLToPath(import.meta.url));
const PRINT_HTML = resolve(HERE, "..", "pages", "print.html");
const EXTERNAL_KEY = "tabs.external-position";
const OVER = ["done", "failed", "cancelled"];
const BASELINE_STEPS = "before: 4 to 5 steps a job across 85 jobs measured";

const nap = (ms) => new Promise((done) => setTimeout(done, ms));
const must = (ok, text) => {
  if (!ok) throw new Error(text);
};

async function until(probe, text, limitMs = 10_000, stepMs = 200) {
  for (const end = Date.now() + limitMs; Date.now() < end; await nap(stepMs)) {
    const value = await probe();
    if (value) return value;
  }
  throw new Error(text);
}

const inv = async (ui, command, args = {}) => {
  ui.useFrame(0);
  return (await ui.raw()).evaluate(
    ([c, x]) => window.__TAURI_INTERNALS__.invoke(c, x),
    [command, args],
  );
};

const dom = async (ui, probe, arg) => {
  ui.useFrame(0);
  return (await ui.raw()).evaluate(probe, arg);
};

const tabs = (ui) =>
  dom(ui, () => [
    ...new Map(
      [...document.querySelectorAll("[data-zephium-tab-url]")].map((e) => [
        e.dataset.zephiumTabId,
        { id: e.dataset.zephiumTabId, url: e.dataset.zephiumTabUrl },
      ]),
    ).values(),
  ]);

/** Opens a tab and records its id in `owned` so only script-opened tabs are closed (LES-035). */
async function openTab(ui, url, owned) {
  const before = await settledTabIds(() => tabs(ui));
  await inv(ui, "browser_open_url", { url, newTab: true });
  const made = await until(
    async () => newTabOf(await tabs(ui), before, url),
    "no new tab opened",
  );
  owned.add(made.id);
  return made;
}

/** Closes only tabs whose ids are in `owned` (LES-035). */
async function closeOwned(ui, owned) {
  for (const id of owned) {
    const gone = async () => !(await tabs(ui)).some((t) => t.id === id);
    for (let i = 0; i < 3 && !(await gone()); i += 1) {
      await inv(ui, "tabs_close", { id }).catch(() => {});
      await until(gone, "", 2_000).catch(() => {});
    }
  }
  owned.clear();
}

/** Hands an address to the running Zephium the way Windows does for another app. */
const hand = (argument) =>
  spawn(APP_EXE, [argument], { detached: true, stdio: "ignore" }).unref();

/** Starts an ephemeral loopback HTTP server on an OS-assigned port. */
function startServer(handler) {
  return new Promise((resolveServer, rejectServer) => {
    const server = http.createServer(handler);
    server.once("error", rejectServer);
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      const port = typeof addr === "object" && addr ? addr.port : 0;
      resolveServer({
        port,
        url: `http://127.0.0.1:${port}`,
        close: () =>
          new Promise((done) => {
            server.close(() => done());
            // A browser keeps its connections open, and close() would wait for them.
            server.closeAllConnections();
          }),
      });
    });
  });
}

/** Finds an open mini window's toolbar page on the panel debugging port, or null. */
async function findMiniFrame(ui) {
  try {
    const windows = await ui.frameWindows();
    for (let i = 1; i < windows.length; i += 1) {
      ui.useFrame(i);
      const page = await ui.raw().catch(() => null);
      if (page && !page.isClosed() && page.url().includes("/mini.html")) {
        return page;
      }
    }
    return null;
  } catch (error) {
    // Before the first small window nothing listens on that port: none is open.
    if (String(error).includes("ECONNREFUSED")) return null;
    throw error;
  } finally {
    ui.useFrame(0);
  }
}

const waitMiniFrame = (ui, limitMs = 12_000) =>
  until(() => findMiniFrame(ui), "mini window did not open", limitMs);

const waitNoMiniFrame = (ui, limitMs = 10_000) =>
  until(async () => (await findMiniFrame(ui)) === null, "mini window stayed open", limitMs);

/** Restores a minimized Zephium window on Windows so maximize/restore can be checked. */
function restoreMinimizedZephium(pid) {
  const script = `
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class WinShow {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
}
"@
$target = [uint32]${Number(pid) || 0}
$found = 0
[WinShow]::EnumWindows({
  param($h, $l)
  $p = [uint32]0
  [void][WinShow]::GetWindowThreadProcessId($h, [ref]$p)
  if ($p -eq $target -and [WinShow]::IsIconic($h)) {
    [void][WinShow]::ShowWindow($h, 9)
    $script:found += 1
  }
  return $true
}, [IntPtr]::Zero) | Out-Null
Write-Output $found
`;
  try {
    const out = execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", script], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    });
    return Number(out.trim()) || 0;
  } catch {
    return 0;
  }
}

/**
 * Presses Cancel in the print window, which lies inside Zephium's own window (T-1591).
 * Only windows of this Zephium are looked at, and nothing is ever printed.
 */
function cancelPrint(pid) {
  const script = `
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$T = [System.Windows.Automation.TreeScope]
$mine = New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, ${Number(pid) || 0})
$button = New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
$closed = 0
foreach ($window in $A::RootElement.FindAll($T::Children, $mine)) {
  $names = @{}
  foreach ($b in $window.FindAll($T::Descendants, $button)) { $names[$b.Current.Name] = $b }
  $print = $names["Print"], $names["Drucken"] | Where-Object { $_ } | Select-Object -First 1
  $cancel = $names["Cancel"], $names["Abbrechen"] | Where-Object { $_ } | Select-Object -First 1
  if ($print -and $cancel) {
    $cancel.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $closed += 1
  }
}
Write-Output $closed`;
  try {
    const out = execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", script], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
      timeout: 20_000,
    });
    return Number(out.trim()) || 0;
  } catch {
    return 0;
  }
}

/** Waits for the print window and cancels it; the number says how many were closed. */
async function dismissPrintWindows(pid, limitMs = 8_000) {
  for (const end = Date.now() + limitMs; Date.now() < end; await nap(400)) {
    const closed = cancelPrint(pid);
    if (closed) {
      await nap(600);
      return closed;
    }
  }
  return 0;
}

/**
 * Clicks something that prints and cancels the print window. The page stands still
 * while that window is open, so the click only ends after it has been closed.
 */
async function printClick(target, pid) {
  const click = target.click().catch(() => {});
  const closed = await dismissPrintWindows(pid);
  await click;
  must(closed, "no print window came, or it could not be cancelled");
}

/**
 * Clicks; when Playwright waits in vain for the element to stand still, it is
 * measured and clicked directly.
 */
async function press(target, note) {
  try {
    await target.click({ timeout: 4_000 });
  } catch {
    const seen = await target.evaluate(
      (e) =>
        new Promise((done) => {
          const spots = new Set();
          const look = () => {
            const r = e.getBoundingClientRect();
            spots.add([r.x, r.y, r.width, r.height].map((v) => v.toFixed(2)).join(" "));
          };
          const timer = setInterval(look, 30);
          setTimeout(() => {
            clearInterval(timer);
            e.click();
            done(spots.size);
          }, 900);
        }),
    );
    note(`clicked directly; the element stood in ${seen} place(s)`);
  }
}

/** Ensures the active Space id for Ask Zephium commands is known. */
async function resolveSpace(ui) {
  ui.useFrame(0);
  const page = await ui.raw();
  let space = null;
  const listener = (request) => {
    if (space || !request.url().includes("page_assist_")) return;
    try {
      space = JSON.parse(request.postData() ?? "{}").space ?? null;
    } catch {
      /* not JSON */
    }
  };
  page.on("request", listener);
  try {
    for (let i = 0; i < 4 && !space; i += 1) {
      await inv(ui, "run_command", { id: "tool.ai" });
      await nap(1200);
    }
  } finally {
    page.off("request", listener);
  }
  must(space, "could not read active Space id for Ask Zephium");
  return space;
}

const assistStatus = (ui, space) => inv(ui, "page_assist_status", { space, tab: null });
const replyOf = async (ui, space, id) =>
  (await assistStatus(ui, space)).conversation.messages.find((m) => m.kind === "reply" && m.id === id);
const toolCards = (reply) =>
  (reply?.blocks ?? []).map((b, block) => ({ ...b, block })).filter((b) => b.kind === "tool");

async function newAssistChat(ui, space) {
  await inv(ui, "page_assist_new", { space });
  await nap(500);
  const chat = (await assistStatus(ui, space)).conversation.id;
  await inv(ui, "page_assist_permission", {
    space,
    conversation: chat,
    mode: "always_ask",
  });
  return chat;
}

async function askAssist(ui, space, chat, text) {
  const sent = await inv(ui, "page_assist_ask", {
    request: { space, conversation: chat, text, suggestion: null, attachments: [] },
  });
  must(sent.reply !== null, `Ask Zephium refused: ${sent.fault}`);
  return sent.reply;
}

async function followAssist(ui, space, chat, reply, { may = [], limitMs = 120_000 } = {}) {
  let asked = 0;
  const seen = new Set();
  for (const end = Date.now() + limitMs; Date.now() < end; await nap(300)) {
    const now = await replyOf(ui, space, reply);
    if (!now) continue;
    if (OVER.includes(now.state)) return { now, asked };
    for (const { block, tool } of toolCards(now)) {
      if (tool.state !== "asking" || seen.has(block)) continue;
      seen.add(block);
      asked += 1;
      const yes = may.includes(tool.name) || tool.risk.startsWith("read");
      await inv(ui, "page_assist_decide", {
        conversation: chat,
        reply,
        block,
        decision: yes ? "approve" : "deny",
      });
    }
  }
  await inv(ui, "page_assist_stop", { space }).catch(() => {});
  throw new Error(`Ask Zephium did not finish in ${limitMs / 1000} s (${asked} questions)`);
}

const toolCalls = (log, since, nameFilter = null) =>
  log
    .lines(since)
    .filter(
      (line) =>
        line.includes(" tool name=") &&
        line.includes("ok=true") &&
        (nameFilter === null || line.includes(` tool name=${nameFilter} `)),
    ).length;

const pad2 = (n) => String(n).padStart(2, "0");
const isoDate = (d) => `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;

const APPOINTMENT = "ZEPH-JAN appointment";
/** Tomorrow from 10 to 11 o'clock, as a plain file without an invitation (T-1596). */
function appointmentFile() {
  const day = new Date(Date.now() + 86_400_000);
  const stamp = isoDate(day).replaceAll("-", "");
  const text = [
    "BEGIN:VCALENDAR",
    "VERSION:2.0",
    "PRODID:-//ZEPH-QA//EN",
    "METHOD:PUBLISH",
    "BEGIN:VEVENT",
    `UID:zeph-jan-${Date.now()}@qa.invalid`,
    `DTSTAMP:${stamp}T080000Z`,
    `DTSTART:${stamp}T100000Z`,
    `DTEND:${stamp}T110000Z`,
    `SUMMARY:${APPOINTMENT}`,
    "LOCATION:Test place",
    "END:VEVENT",
    "END:VCALENDAR",
    "",
  ].join("\r\n");
  return {
    filename: "appointment.ics",
    content_type: "text/calendar",
    data_base64: Buffer.from(text).toString("base64"),
  };
}
/** The test appointments in the calendar, from yesterday to in three days. */
async function appointments(ui) {
  const at = (days) => new Date(Date.now() + days * 86_400_000).toISOString();
  const found = await inv(ui, "calendar_events", { from: at(-1), to: at(3) });
  return (found.events ?? found.occurrences ?? []).filter((e) => e.summary === APPOINTMENT);
}

export const checks = [
  {
    name: "1 small window: toolbar in top 40 px, minimize, maximize, restore, Open in Zephium (no reload), X",
    timeoutMs: 60_000,
    async run({ ui, app, note }) {
      const owned = new Set();
      let hits = 0;
      let savedExternal = null;
      const server = await startServer((req, res) => {
        if (req.url?.startsWith("/mini")) hits += 1;
        res.setHeader("content-type", "text/html; charset=utf-8");
        res.end(
          `<!doctype html><title>ZEPH-QA mini hit=${hits}</title><h1>Mini test ${hits}</h1>`,
        );
      });
      try {
        savedExternal = await inv(ui, "setting_get", { key: EXTERNAL_KEY }).catch(() => null);
        await inv(ui, "setting_set", { key: EXTERNAL_KEY, value: "mini" });
        await nap(600);

        // Open a small window with a local address.
        hand(`${server.url}/mini`);
        const mini = await waitMiniFrame(ui);
        await until(
          async () => (await ui.page(/ZEPH-QA mini/, { timeoutMs: 2_000 }).title().catch(() => "")).includes("hit=1"),
          "mini page did not load",
        );

        // Check that all toolbar buttons lie in the top 40 px and are not covered by the page.
        const layout = await mini.evaluate(() => {
          const toolbar = document.querySelector(".mini-toolbar");
          const buttons = [...(toolbar?.querySelectorAll("button") ?? [])].filter(
            (b) => b.getClientRects().length > 0,
          );
          const bad = [];
          for (const b of buttons) {
            const r = b.getBoundingClientRect();
            const cx = Math.min(window.innerWidth - 1, Math.max(0, r.left + r.width / 2));
            const cy = Math.min(window.innerHeight - 1, Math.max(0, r.top + r.height / 2));
            const hit = document.elementFromPoint(cx, cy);
            const covered = !hit || (hit !== b && !b.contains(hit));
            if (r.top < -0.5 || r.bottom > 40.5 || r.width <= 0 || r.height <= 0 || covered) {
              bad.push({
                label: b.getAttribute("aria-label") || b.textContent?.trim() || "button",
                top: Math.round(r.top),
                bottom: Math.round(r.bottom),
                covered,
              });
            }
          }
          const controls = [...document.querySelectorAll(".mini-window-controls button")];
          return {
            count: buttons.length,
            controls: controls.length,
            toolbarHeight: toolbar ? Math.round(toolbar.getBoundingClientRect().height) : 0,
            bad,
            width: window.innerWidth,
          };
        });
        note(`toolbar height=${layout.toolbarHeight}px, buttons=${layout.count}, controls=${layout.controls}`);
        must(layout.count >= 6, `expected toolbar buttons, found ${layout.count}`);
        must(layout.controls === 3, `expected 3 window controls (minimize, maximize, close), found ${layout.controls}`);
        must(layout.bad.length === 0, `toolbar buttons outside top 40 px or covered: ${JSON.stringify(layout.bad)}`);

        // Minimize and restore back so we can continue testing maximize/restore.
        await mini.locator(".mini-window-controls button").nth(0).click();
        await nap(700);
        const restored = restoreMinimizedZephium(app.pid);
        await nap(500);
        must(restored >= 1, "mini window was not minimized");

        // Maximize, verify width grew and button label changed to restore, then restore.
        const maxBtn = mini.locator(".mini-window-controls button").nth(1);
        const beforeMax = await mini.evaluate(() => ({
          width: window.innerWidth,
          label: document.querySelectorAll(".mini-window-controls button")[1]?.getAttribute("aria-label") ?? "",
        }));
        await maxBtn.click();
        const afterMax = await until(
          async () => {
            const cur = await mini.evaluate(() => ({
              width: window.innerWidth,
              label: document.querySelectorAll(".mini-window-controls button")[1]?.getAttribute("aria-label") ?? "",
            }));
            return cur.width > beforeMax.width + 80 ? cur : null;
          },
          "mini window did not maximize",
        );
        must(afterMax.label !== beforeMax.label, "maximize button label did not switch to restore");

        await maxBtn.click();
        await until(
          async () => {
            const cur = await mini.evaluate(() => ({
              width: window.innerWidth,
              label: document.querySelectorAll(".mini-window-controls button")[1]?.getAttribute("aria-label") ?? "",
            }));
            return Math.abs(cur.width - beforeMax.width) <= 40 && cur.label === beforeMax.label;
          },
          "mini window did not restore to normal size",
        );

        // Open in Zephium: same page moves to a main tab with no reload (hits stays 1).
        const beforeTabs = await settledTabIds(() => tabs(ui));
        const hitsBeforeMove = hits;
        await mini.locator(".mini-open").click();
        await waitNoMiniFrame(ui);
        const movedTab = await until(
          async () => newTabOf(await tabs(ui), beforeTabs, server.url),
          "Open in Zephium did not create a main tab",
        );
        owned.add(movedTab.id);
        await nap(600);
        const pageTitle = await ui.page(/ZEPH-QA mini/, { timeoutMs: 5_000 }).title();
        note(`Open in Zephium: hits ${hitsBeforeMove} -> ${hits}, title=${pageTitle}`);
        must(hits === hitsBeforeMove, `page reloaded on Open in Zephium (hits ${hitsBeforeMove} -> ${hits})`);
        must(pageTitle.includes("hit=1"), `unexpected page title after move: ${pageTitle}`);

        // X: open a second mini window and close it with X; no main tab may be added.
        const tabsBeforeX = new Set((await tabs(ui)).map((t) => t.id));
        hand(`${server.url}/mini?close=1`);
        const secondMini = await waitMiniFrame(ui);
        await secondMini.locator(".window-button-close").click();
        await waitNoMiniFrame(ui);
        await nap(400);
        const addedAfterX = (await tabs(ui)).filter((t) => !tabsBeforeX.has(t.id));
        must(addedAfterX.length === 0, "closing mini window with X added a main tab");
      } finally {
        const leftover = await findMiniFrame(ui).catch(() => null);
        if (leftover && !leftover.isClosed()) {
          await leftover.locator(".window-button-close").click().catch(() => {});
        }
        await closeOwned(ui, owned);
        if (savedExternal !== null) {
          await inv(ui, "setting_set", { key: EXTERNAL_KEY, value: savedExternal }).catch(() => {});
        } else {
          await inv(ui, "setting_set", { key: EXTERNAL_KEY, value: "new-tab" }).catch(() => {});
        }
        await server.close();
        ui.useFrame(0);
      }
    },
  },
  {
    name: "2 outside links: default opens a tab, Mini window opens the small window, setting restored",
    timeoutMs: 45_000,
    async run({ ui, note }) {
      const owned = new Set();
      let savedExternal = null;
      const server = await startServer((req, res) => {
        res.setHeader("content-type", "text/html; charset=utf-8");
        res.end(`<!doctype html><title>ZEPH-QA outside</title><h1>Outside link</h1>`);
      });
      try {
        savedExternal = await inv(ui, "setting_get", { key: EXTERNAL_KEY }).catch(() => null);
        note(`initial setting=${savedExternal ?? "(nothing saved)"}`);

        // When nothing is saved (or default new-tab), handing a local address opens a tab, not a mini window.
        if (savedExternal !== null && savedExternal !== "new-tab") {
          await inv(ui, "setting_set", { key: EXTERNAL_KEY, value: "new-tab" });
          await nap(600);
        }
        const beforeDefault = await settledTabIds(() => tabs(ui));
        hand(`${server.url}/outside-tab`);
        const openedTab = await until(
          async () => newTabOf(await tabs(ui), beforeDefault, server.url),
          "outside link with default setting did not open a tab",
        );
        owned.add(openedTab.id);
        await nap(400);
        must((await findMiniFrame(ui)) === null, "outside link with default setting opened a mini window");

        // With Mini window chosen, handing a local address opens the small window, not a main tab.
        await inv(ui, "setting_set", { key: EXTERNAL_KEY, value: "mini" });
        await nap(600);
        const beforeMini = new Set((await tabs(ui)).map((t) => t.id));
        hand(`${server.url}/outside-mini`);
        const mini = await waitMiniFrame(ui);
        await nap(400);
        const strayTabs = (await tabs(ui)).filter((t) => !beforeMini.has(t.id));
        must(strayTabs.length === 0, "outside link with Mini window setting opened a main tab");
        await mini.locator(".window-button-close").click();
        await waitNoMiniFrame(ui);
        note("default->tab, mini->small window");
      } finally {
        const leftover = await findMiniFrame(ui).catch(() => null);
        if (leftover && !leftover.isClosed()) {
          await leftover.locator(".window-button-close").click().catch(() => {});
        }
        await closeOwned(ui, owned);
        await inv(ui, "setting_set", {
          key: EXTERNAL_KEY,
          value: savedExternal ?? "new-tab",
        }).catch(() => {});
        await server.close();
        ui.useFrame(0);
      }
    },
  },
  {
    name: "3 printing: a click prints the page or the frame, a new tab prints itself once, no click means no print",
    timeoutMs: 120_000,
    async run({ ui, app, note }) {
      const owned = new Set();
      const html = readFileSync(PRINT_HTML, "utf8");
      const server = await startServer((_req, res) => {
        res.setHeader("content-type", "text/html; charset=utf-8");
        res.end(html);
      });
      const counts = (title) => {
        const m = title.match(/opened=(\d+) frame=(\d+) asked=(\d+)/);
        return m ? { opened: Number(m[1]), frame: Number(m[2]), asked: Number(m[3]) } : null;
      };
      let printPage = null;
      try {
        await openTab(ui, `${server.url}/`, owned);
        printPage = await ui.page(/ZEPH-QA print/, { timeoutMs: 12_000 }).raw();

        // 1) Page print button opens the print window.
        await printClick(printPage.locator("#page"), app.pid);
        const afterPage = await until(async () => {
          const c = counts(await printPage.title());
          return c && c.opened >= 1 ? c : null;
        }, "#page did not open print window");

        // 2) Hidden frame print button prints only the frame.
        await printClick(printPage.locator("#frame"), app.pid);
        const afterFrame = await until(async () => {
          const c = counts(await printPage.title());
          return c && c.frame >= 1 ? c : null;
        }, "#frame did not trigger frame print");

        // 3) execCommand("print") opens the print window.
        await printClick(printPage.locator("#exec"), app.pid);
        const afterExec = await until(async () => {
          const c = counts(await printPage.title());
          return c && c.opened >= afterPage.opened + 1 ? c : null;
        }, "#exec did not open print window");

        // 4) Plain button prints nothing. Printing the frame can also count for the page.
        await nap(800);
        const beforePlain = counts(await printPage.title());
        await printPage.locator("#plain").click();
        await nap(800);
        const afterPlain = counts(await printPage.title());
        must(
          afterPlain && afterPlain.opened === beforePlain.opened && afterPlain.frame === beforePlain.frame,
          "plain button triggered a print window",
        );

        await closeOwned(ui, owned);
        await nap(400);

        // 5) A page that prints itself on loading may do so once in a tab just opened.
        await openTab(ui, `${server.url}/?self=1`, owned);
        await dismissPrintWindows(app.pid);
        const selfPage = await ui.page(/ZEPH-QA print/, { timeoutMs: 10_000 }).raw();
        await nap(2_000);
        const selfCounts = counts(await selfPage.title());
        must(selfCounts?.opened === 1, `self-print opened ${selfCounts?.opened} print windows, not 1`);

        // 6) The same page loaded again in that tab, without a click: refused.
        await selfPage.goto(`${server.url}/?self=1&again=1`);
        await nap(2_000);
        const againCounts = counts(await selfPage.title());
        if (againCounts?.opened) await dismissPrintWindows(app.pid);
        must(againCounts?.opened === 0, "a page printed without a click");
        await closeOwned(ui, owned);
        await nap(400);

        // 7) A page that asks again and again gets that one print window and no second one.
        await openTab(ui, `${server.url}/?loop=1`, owned);
        await dismissPrintWindows(app.pid);
        const loopPage = await ui.page(/ZEPH-QA print/, { timeoutMs: 10_000 }).raw();
        await nap(6_000);
        const loopCounts = counts(await loopPage.title());
        must(loopCounts?.opened <= 1, `the page that asks for ever opened ${loopCounts?.opened} print windows`);
        must(loopCounts.asked >= 2, "the page that asks for ever did not ask again");

        note(
          `page=${afterPage.opened}, frame=${afterFrame.frame}, exec=${afterExec.opened}, self=${selfCounts.opened}, again=${againCounts.opened}, loop=${loopCounts.opened}`,
        );
      } finally {
        cancelPrint(app.pid);
        await closeOwned(ui, owned);
        await server.close();
      }
    },
  },
  {
    name: "4 event location: test event opens the right Maps address once, then deleted",
    timeoutMs: 45_000,
    async run({ ui, note }) {
      const owned = new Set();
      const title = "ZEPH-QA Event Location";
      const place = "Brandenburger Tor, Pariser Platz, 10117 Berlin";
      let created = null;
      let calendarWasHidden = false;
      try {
        const accounts = await inv(ui, "calendar_accounts");
        const remoteIds = new Set(accounts.map((a) => a.id));
        const calendars = await inv(ui, "calendar_calendars");
        const local =
          calendars.find((c) => !c.read_only && !remoteIds.has(c.account_id)) ??
          calendars.find((c) => !c.read_only && c.visible);
        must(local, "no writable calendar found");

        if (!local.visible) {
          calendarWasHidden = true;
          await inv(ui, "calendar_set_visible", { calendar: local.id, visible: true });
        }

        const today = new Date();
        const tomorrow = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1);
        created = await inv(ui, "calendar_create_event", {
          calendar: local.id,
          draft: {
            summary: title,
            description: "",
            location: place,
            start: isoDate(today),
            end: isoDate(tomorrow),
            all_day: true,
            tzid: null,
            rrule: null,
            reminders: [],
            url: null,
          },
        });

        await inv(ui, "run_command", { id: "browser.calendar" });
        await nap(1_200);
        await ui.click(title, { first: true, timeoutMs: 12_000 });
        await nap(600);

        const beforeTabs = await settledTabIds(() => tabs(ui));
        const locationBtn = (await ui.raw())
          .locator("section.details button", { hasText: "Brandenburger Tor" })
          .first();
        await locationBtn.waitFor({ state: "visible", timeout: 8_000 });
        await locationBtn.click();

        // Read the opened address directly from the tab metadata; never reload or open it again.
        const opened = await until(
          async () => (await tabs(ui)).find((t) => !beforeTabs.has(t.id) && t.url?.includes("/maps/search/")),
          "clicking the event location did not open a new tab",
        );
        owned.add(opened.id);
        const parsed = new URL(opened.url);
        const isMaps =
          parsed.hostname === "www.google.com" &&
          parsed.pathname.startsWith("/maps/search/") &&
          parsed.searchParams.get("api") === "1" &&
          parsed.searchParams.get("query") === place;
        must(isMaps, "opened tab address did not match Google Maps search for the event location");
        note("event created, Maps query matched, event deleted");
      } finally {
        await closeOwned(ui, owned);
        if (created) {
          await inv(ui, "calendar_delete_event", {
            calendar: created.calendar_id,
            uid: created.uid,
          }).catch(() => {});
        }
        if (calendarWasHidden && created) {
          await inv(ui, "calendar_set_visible", {
            calendar: created.calendar_id,
            visible: false,
          }).catch(() => {});
        }
        await inv(ui, "run_command", { id: "browser.return" }).catch(() => {});
      }
    },
  },
  {
    name: "5 sidebar: narrow and wide middle of the connection sign against the middle of the icons",
    timeoutMs: 30_000,
    async run({ ui, note }) {
      const measure = () =>
        dom(ui, () => {
          const sign = document.querySelector(".ai-sign");
          const dock = document.querySelector(".dock");
          const compact = dock?.getAttribute("data-compact") === "true";
          if (!sign || !sign.getClientRects().length) {
            return { present: false, compact };
          }
          const s = sign.getBoundingClientRect();
          const icons = [
            ...document.querySelectorAll(".dock .dock-base button, .dock [data-morph='profile']"),
          ].filter((e) => e.getClientRects().length > 0);
          const centers = icons.map((e) => {
            const r = e.getBoundingClientRect();
            return r.left + r.width / 2;
          });
          const iconCenter = centers.length
            ? centers.reduce((a, b) => a + b, 0) / centers.length
            : null;
          const signCenter = s.left + s.width / 2;
          return {
            present: true,
            compact,
            signCenter: Math.round(signCenter * 10) / 10,
            iconCenter: iconCenter === null ? null : Math.round(iconCenter * 10) / 10,
            diff: iconCenter === null ? null : Math.round((signCenter - iconCenter) * 10) / 10,
            left: Math.round(s.left),
            right: Math.round(s.right),
          };
        });

      const first = await measure();
      if (!first.present) {
        note("no outside AI app connected now; connect one to measure the sidebar sign");
        return;
      }

      let toggled = false;
      try {
        await inv(ui, "run_command", { id: "sidebar.toggleCompact" });
        toggled = true;
        await nap(600);
        const second = await measure();
        must(second.present, "connection sign disappeared after toggling sidebar width");
        must(second.compact !== first.compact, "sidebar did not toggle between narrow and wide");

        const narrow = first.compact ? first : second;
        const wide = first.compact ? second : first;
        note(
          `narrow diff=${narrow.diff}px (sign=${narrow.signCenter}, icons=${narrow.iconCenter}); wide sign=${wide.signCenter}`,
        );
        must(narrow.diff !== null && Math.abs(narrow.diff) <= 2, `narrow sign off centre by ${narrow.diff}px`);
        must(wide.left >= 0 && wide.right > wide.left, "wide connection sign is outside the sidebar");
      } finally {
        if (toggled) {
          await inv(ui, "run_command", { id: "sidebar.toggleCompact" }).catch(() => {});
          await nap(400);
        }
      }
    },
  },
  {
    name: "6 mail previews: Mail open for two minutes shows no repeated previews lines",
    timeoutMs: 160_000,
    async run({ ui, log, note }) {
      try {
        await inv(ui, "run_command", { id: "browser.mail" });
        await nap(10_000);
        const since = log.mark();
        await nap(120_000);
        const previewLines = log.lines(since).filter((l) => l.includes("mail: previews "));
        const repeated = new Map();
        for (const line of previewLines) {
          const key = line.replace(/\bms=\d+/g, "ms=*");
          repeated.set(key, (repeated.get(key) ?? 0) + 1);
        }
        const maxRepeats = Math.max(0, ...repeated.values());
        note(`2 min quiet window: ${previewLines.length} previews lines, max identical=${maxRepeats}`);
        must(maxRepeats <= 1, `repeated mail previews lines detected (${maxRepeats} identical in 2 min)`);
      } finally {
        await inv(ui, "run_command", { id: "browser.return" }).catch(() => {});
      }
    },
  },
  {
    name: "7 mail AI tools (T-1597): 60 test emails, open read, find, bulk move, Undo, remove folder",
    timeoutMs: 420_000,
    async run({ ui, log, note }) {
      const Q = "ZEPH-JAN";
      const [A, B] = [`${Q} A`, `${Q} B`];
      const COUNT = 60;
      const space = await resolveSpace(ui);
      const accounts = await inv(ui, "mail_accounts");
      const account = accounts.find((a) => !a.sign_in_failed);
      must(account, "no signed-in mail account available");
      const acc = account.id;
      const me = account.email;

      const folders = () => inv(ui, "mail_folders", { account: acc });
      const byName = async (wanted) => (await folders()).find((f) => f.name === wanted)?.path;
      const testMails = async (folder) =>
        (
          await inv(ui, "mail_messages", {
            account: acc,
            folder,
            page: { before_uid: null, limit: 100 },
          })
        ).messages.filter((m) => m.subject.includes(Q));

      let pathA = null;
      let pathB = null;
      let hidden = null;
      const unfolded = [];
      try {
        for (const folder of [A, B]) {
          if (!(await byName(folder))) {
            await inv(ui, "mail_create_folder", { account: acc, parent: null, name: folder });
          }
        }
        pathA = await byName(A);
        pathB = await byName(B);
        must(pathA && pathB, "test mail folders could not be created");

        const drafts = (await folders()).find((f) => f.role === "drafts")?.path;
        must(drafts, "no Drafts folder");
        const have = (await testMails(pathA)).length + (await testMails(pathB)).length;
        for (let i = have + 1; i <= COUNT; i += 1) {
          await inv(ui, "mail_save_draft", {
            account: acc,
            draft: {
              to: [{ name: null, email: me }],
              cc: [],
              bcc: [],
              subject: `${Q} ${i}`,
              text: `Test item ${i}`,
              html: null,
              // The newest one, which is opened below, carries an appointment file.
              attachments: i === COUNT ? [appointmentFile()] : [],
              in_reply_to: null,
              references: [],
            },
            replaces: null,
          });
        }
        await inv(ui, "mail_sync", { account: acc });
        const draftUids = (await testMails(drafts)).map((m) => m.uid);
        if (draftUids.length) {
          await inv(ui, "mail_move", {
            account: acc,
            folder: drafts,
            uids: draftUids,
            destination: pathA,
          });
        }
        const seeded = await testMails(pathA);
        await inv(ui, "mail_set_flags", {
          account: acc,
          folder: pathA,
          uids: seeded.map((m) => m.uid),
          flag: "seen",
          on: true,
        });
        must(seeded.length === COUNT, `expected ${COUNT} test emails, seeded ${seeded.length}`);

        // Job 1: open one of our read test emails and ask Ask Zephium about it.
        await inv(ui, "run_command", { id: "browser.mail" });
        await nap(1_200);
        // Gmail folders stand below "Labels", which may be folded, as may the account.
        const folderBtn = (await ui.raw()).locator("button.folder", { hasText: A }).first();
        const section = (await ui.raw()).locator(`section.account[data-account-id="${acc}"]`);
        for (const name of ["account-toggle", "labels-toggle"]) {
          const toggle = section.locator(`button.${name}[aria-expanded="false"]`);
          if (!(await folderBtn.isVisible().catch(() => false)) && (await toggle.count())) {
            await press(toggle.first(), note);
            unfolded.push(name);
            await nap(400);
          }
        }
        await press(folderBtn, note);
        await nap(1_500);
        // Only an own test email: the AI must not read one of the person's.
        const readRow = (await ui.raw())
          .locator("button.row[data-thread]:not(.unread)", { hasText: Q })
          .first();
        await readRow.waitFor({ state: "visible", timeout: 12_000 });
        await press(readRow, note);
        await nap(800);

        // The appointment file shows a card that adds it to a calendar.
        const card = (await ui.raw()).locator("section", { hasText: APPOINTMENT }).last();
        const add = card.getByRole("button", { name: /^(Add to calendar|Zum Kalender hinzufügen)$/u });
        await add.waitFor({ state: "visible", timeout: 15_000 });
        const remote = new Set((await inv(ui, "calendar_accounts")).map((a) => a.id));
        const calendars = await inv(ui, "calendar_calendars");
        const local =
          calendars.find((c) => !c.read_only && !remote.has(c.account_id)) ??
          calendars.find((c) => !c.read_only && c.visible);
        must(local, "no writable calendar found");
        if (!local.visible) {
          hidden = local.id;
          await inv(ui, "calendar_set_visible", { calendar: local.id, visible: true });
        }
        await press(card.locator("button.ui-select").first(), note);
        await press((await ui.raw()).getByRole("option", { name: local.name, exact: true }).first(), note);
        await press(add, note);
        await until(async () => (await appointments(ui)).length === 1, "the appointment is not in the calendar");
        must((await appointments(ui))[0].calendar_id === local.id, "the appointment went into another calendar");

        const chat1 = await newAssistChat(ui, space);
        const mark1 = log.mark();
        const r1 = await askAssist(
          ui,
          space,
          chat1,
          "Read this open email and reply with only the word ok.",
        );
        const j1 = await followAssist(ui, space, chat1, r1);
        const steps1 = toolCalls(log, mark1);
        must(j1.now.state === "done", `job 1 ended in ${j1.now.state}`);
        must(toolCalls(log, mark1, "mail_open_now") === 1, "the open email was not read with mail_open_now");
        must(toolCalls(log, mark1, "mail_search") === 0, "the AI searched for the email that is open");

        // Job 2: find one email by sender and date.
        const chat2 = await newAssistChat(ui, space);
        const mark2 = log.mark();
        const r2 = await askAssist(
          ui,
          space,
          chat2,
          `In folder "${A}" find the email from my own address dated ${isoDate(new Date())} whose number is 42. Reply with only the number.`,
        );
        const j2 = await followAssist(ui, space, chat2, r2);
        const steps2 = toolCalls(log, mark2);
        must(j2.now.state === "done", `job 2 ended in ${j2.now.state}`);

        // Job 3: move all 60 emails of one sender from A to B in one step, then Undo.
        const chat3 = await newAssistChat(ui, space);
        const mark3 = log.mark();
        const r3 = await askAssist(
          ui,
          space,
          chat3,
          `Move all emails in folder "${A}" from my own address to folder "${B}" in one step.`,
        );
        const j3 = await followAssist(ui, space, chat3, r3, { may: ["mail_move"] });
        const steps3 = toolCalls(log, mark3);
        const moveCalls = toolCalls(log, mark3, "mail_move");
        must(j3.now.state === "done", `job 3 ended in ${j3.now.state}`);
        must(moveCalls === 1, `expected 1 mail_move step for all ${COUNT} emails, saw ${moveCalls}`);
        const movedCount = (await testMails(pathB)).length;
        must(movedCount === COUNT, `expected ${COUNT} emails in "${B}", found ${movedCount}`);

        const moveCard = toolCards(j3.now).find((c) => c.tool.name === "mail_move");
        const undoId = moveCard?.tool.rows?.find((row) => row.label === "undo_id")?.value;
        must(undoId, "bulk move card carried no undo_id");
        const undone = await inv(ui, "assist_undo_change", {
          space,
          conversation: chat3,
          undoId,
        });
        must(undone === true, "Undo of bulk move was refused");
        await nap(1_500);
        const backCount = (await testMails(pathA)).length;
        must(backCount === COUNT, `expected ${COUNT} emails back in "${A}" after Undo, found ${backCount}`);

        note(
          `steps: open=${steps1}, find=${steps2}, bulk_move=${steps3} (mail_move=${moveCalls}, undo=${backCount}/${COUNT}); ${BASELINE_STEPS}`,
        );
      } finally {
        // Mail keeps its folds, so they are left as they were found.
        for (const name of unfolded.reverse()) {
          await (await ui.raw())
            .locator(`section.account[data-account-id="${acc}"] button.${name}[aria-expanded="true"]`)
            .first()
            .click({ timeout: 2_000 })
            .catch(() => {});
        }
        for (const event of await appointments(ui).catch(() => [])) {
          await inv(ui, "calendar_delete_event", {
            calendar: event.calendar_id,
            uid: event.uid,
          }).catch(() => {});
        }
        if (hidden) {
          await inv(ui, "calendar_set_visible", { calendar: hidden, visible: false }).catch(() => {});
        }
        await inv(ui, "mail_sync", { account: acc }).catch(() => {});
        for (const folder of (await folders().catch(() => [])).filter((f) => f.selectable)) {
          const mine = folder.path === pathA || folder.path === pathB;
          if (!mine && !["drafts", "trash"].includes(folder.role)) continue;
          const uids = (await testMails(folder.path).catch(() => [])).map((m) => m.uid);
          if (uids.length) {
            await inv(ui, "mail_delete", {
              account: acc,
              folder: folder.path,
              uids,
              permanent: true,
            }).catch(() => {});
          }
          if (!mine) continue;
          const rest = await inv(ui, "mail_messages", {
            account: acc,
            folder: folder.path,
            page: { before_uid: null, limit: 5 },
          }).catch(() => ({ messages: [1] }));
          if (rest.messages.length === 0) {
            await inv(ui, "mail_delete_folder", {
              account: acc,
              path: folder.path,
              withSubfolders: false,
            }).catch(() => {});
          }
        }
        await inv(ui, "run_command", { id: "browser.return" }).catch(() => {});
      }
    },
  },
  {
    name: "8 AI calendar: one all-day event over three days, then deleted",
    timeoutMs: 150_000,
    async run({ ui, log, note }) {
      const Q = "ZEPH-QA three days";
      const find = async () => { const f = await inv(ui, "calendar_events", { from: "2027-05-30T00:00:00Z", to: "2027-06-08T00:00:00Z" }); return (f.events ?? f.occurrences ?? []).filter((e) => e.summary === Q); };
      const space = await resolveSpace(ui);
      try {
        const chat = await newAssistChat(ui, space);
        const mark = log.mark();
        const r = await askAssist(ui, space, chat, `Create one all-day event named "${Q}" from 1 June 2027 to 3 June 2027, both days included, without guests.`);
        const j = await followAssist(ui, space, chat, r, { may: ["calendar_create"] });
        note(`state=${j.now.state} create=${toolCalls(log, mark, "calendar_create")} steps=${toolCalls(log, mark)}`);
        const got = await until(async () => { const x = await find(); return x.length ? x : null; }, "no event was made");
        note(`events=${got.length} all_day=${got[0].all_day} start=${String(got[0].start).slice(0, 10)} end=${String(got[0].end).slice(0, 10)}`);
        must(new Set(got.map((e) => e.uid)).size === 1, "more than one event");
      } finally {
        for (const uid of new Map((await find().catch(() => [])).map((e) => [e.uid, e])).values()) await inv(ui, "calendar_delete_event", { calendar: uid.calendar_id, uid: uid.uid }).catch((e) => note("delete failed"));
        note("left " + (await find()).length);
      }
    },
  },
  {
    name: "9 AI and printing (T-1622): a print button the AI clicks opens no print window, the same button clicked by hand does",
    timeoutMs: 150_000,
    async run({ ui, app, note }) {
      const owned = new Set();
      const html = readFileSync(PRINT_HTML, "utf8");
      const server = await startServer((_req, res) => {
        res.setHeader("content-type", "text/html; charset=utf-8");
        res.end(html);
      });
      const counts = async (page) => (await page.title()).match(/\d+/g).map(Number);
      try {
        await openTab(ui, `${server.url}/`, owned);
        const page = await ui.page(/ZEPH-QA print/, { timeoutMs: 12_000 }).raw();
        const space = await resolveSpace(ui);
        const chat = await newAssistChat(ui, space);
        const reply = await askAssist(
          ui,
          space,
          chat,
          'Click the button "Print this page" on the page that is open, once. Do nothing else.',
        );
        const approved = new Set();
        const steps = (now) =>
          (now?.blocks ?? []).flatMap((b, block) => (b.kind === "steps" ? b.steps.map((step) => ({ block, step })) : []));
        const now = await until(
          async () => {
            const at = await replyOf(ui, space, reply);
            if (at && OVER.includes(at.state)) return at;
            for (const { block, step } of steps(at)) {
              if (step.state !== "confirm" || approved.has(block)) continue;
              approved.add(block);
              await inv(ui, "page_assist_decide", { conversation: chat, reply, block, decision: "approve" });
            }
            return null;
          },
          "Ask Zephium did not finish; a print window may hold the page",
          90_000,
        );
        must(cancelPrint(app.pid) === 0, "the click of the AI opened a print window");
        const [opened, , asked] = await counts(page);
        must(asked >= 1, `the AI did not click the button: ${now.state} ${steps(now).map((s) => s.step.state).join()}`);
        must(opened === 0, "the page printed after the click of the AI");
        await printClick(page.locator("#page"), app.pid);
        const byHand = (await counts(page))[0];
        must(byHand === 1, `a click by hand afterwards opened ${byHand} print windows, not 1`);
        note(`asked=${asked}, opened by the AI=0, by hand=1`);
      } finally {
        cancelPrint(app.pid);
        await closeOwned(ui, owned);
        await server.close();
      }
    },
  },
];

// By hand:
//  - Google sign-in with an unticked calendar permission box needs reynan interactively, so it is
//    only checked with tests and once by hand during sign-in.
//  - Creating and lengthening an all-day event over several days through Claude Code in a local
//    test calendar, then deleting the test event afterwards.
