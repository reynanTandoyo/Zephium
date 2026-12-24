#!/usr/bin/env node
// Fork-owned live QA runner (T-1162, DEC-124). Usage:
//   node scripts/fork/live/run.mjs <checklist.mjs> [--attach] [--keep-open]
//        [--only <regex>] [--out <dir>] [--list] [--no-final-log-check]
// Starts the installed Zephium Custom with --qa-control, attaches Playwright to
// its two debugging ports, runs the checks of the checklist module and prints
// pass/fail with durations. Closes Zephium at the end unless --keep-open.
// Documentation: docs/fork-live-qa.md
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { LOG_FILE, closePid, isAlive, startApp } from "./lib/app.mjs";
import { createConnections } from "./lib/connections.mjs";
import { createLog } from "./lib/log.mjs";
import { normalizeChecklist } from "./lib/checklist.mjs";
import { loadPlaywright } from "./lib/playwright.mjs";
import { redact, redactError } from "./lib/redact.mjs";
import { createUi } from "./lib/ui.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "..", "..", "..");
const sleep = (ms) => new Promise((resolveSleep) => setTimeout(resolveSleep, ms));

function parseArgs(argv) {
  const args = { attach: false, keepOpen: false, list: false, finalLogCheck: true, only: null, out: null, checklist: null };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--attach") args.attach = true;
    else if (arg === "--keep-open") args.keepOpen = true;
    else if (arg === "--list") args.list = true;
    else if (arg === "--no-final-log-check") args.finalLogCheck = false;
    else if (arg === "--only") args.only = new RegExp(argv[++i] ?? "", "i");
    else if (arg === "--out") args.out = resolve(argv[++i] ?? "");
    else if (arg.startsWith("--")) throw new Error(`unknown option ${arg}`);
    else if (!args.checklist) args.checklist = resolve(arg);
    else throw new Error("only one checklist module can be run");
  }
  if (!args.checklist) throw new Error("usage: run.mjs <checklist.mjs> [--attach] [--keep-open] [--only <regex>] [--list]");
  return args;
}

function withTimeout(promise, ms, name) {
  let timer;
  const timeout = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(`check "${name}" timed out after ${ms} ms`)), ms);
  });
  return Promise.race([promise, timeout]).finally(() => clearTimeout(timer));
}

const seconds = (ms) => `${(ms / 1000).toFixed(1)}s`;

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const checklist = normalizeChecklist(await import(pathToFileURL(args.checklist).href));
  const selected = checklist.checks.filter((check) => !args.only || args.only.test(check.name));
  if (args.list) {
    for (const check of selected) console.log(check.name);
    return 0;
  }
  if (selected.length === 0) throw new Error("no check matches --only");

  const runId = new Date().toISOString().replace(/[:.]/g, "-");
  const outDir = args.out ?? join(repoRoot, "target", "live-qa", runId);
  const results = [];
  const runStart = Date.now();
  const say = (text) => console.log(text);
  const note = (text) => say(`live: ${redact(text)}`);

  say(`live: checklist "${redact(checklist.name, 80)}", ${selected.length} checks`);
  const app = await startApp({ attach: args.attach, note });
  const log = createLog({ file: LOG_FILE, pid: app.pid, sessionStartMs: app.attached ? Date.now() - 5 * 60_000 : app.startedAtMs - 50 });
  const playwright = loadPlaywright();
  const connections = createConnections({ playwright, framePort: app.framePort, pagePort: app.pagePort, panelPort: app.panelPort });
  const ui = createUi(connections);

  let closing = false;
  const closeApp = async () => {
    if (closing) return;
    closing = true;
    if (args.keepOpen) {
      note(`left Zephium running (pid ${app.pid}) as asked`);
      return;
    }
    const result = await closePid(app.pid);
    note(`closed Zephium: ${result}`);
  };
  process.on("SIGINT", () => {
    closeApp().finally(() => process.exit(130));
  });

  const finalChecks = checklist.finalLogCheck && args.finalLogCheck
    ? [{ name: "log: session is clean (no panic, no address)", run: async ({ log: runLog }) => void runLog.clean(), timeoutMs: 10_000 }]
    : [];

  try {
    await log.expect(/qa: control on/, { since: app.startedAtMs - 50, timeoutMs: app.attached ? 2_000 : 20_000 }).then(
      () => note("log shows qa: control on"),
      (error) => note(`warning: ${redactError(error, 200)}`),
    );

    let abort = false;
    for (const check of [...selected, ...finalChecks]) {
      if (abort) {
        results.push({ name: check.name, status: "skipped", ms: 0 });
        say(`SKIP  ${check.name}`);
        continue;
      }
      const notes = [];
      const context = {
        ui,
        log,
        app: { pid: app.pid, alive: () => isAlive(app.pid) },
        note: (text) => notes.push(redact(text)),
        sleep,
      };
      log.beginCheck();
      const started = Date.now();
      let status = "pass";
      let message = "";
      const screenshots = [];
      try {
        if (!isAlive(app.pid)) throw new Error("Zephium is no longer running");
        await withTimeout(Promise.resolve(check.run(context)), check.timeoutMs ?? 30_000, check.name);
      } catch (error) {
        status = "fail";
        message = redactError(error);
        screenshots.push(...(await connections.screenshotAll(outDir, `${results.length + 1}`).catch(() => [])));
        if (check.critical) abort = true;
      }
      const ms = Date.now() - started;
      results.push({ name: check.name, status, ms, message, notes, screenshots });
      say(`${status === "pass" ? "PASS" : "FAIL"}  ${check.name} (${seconds(ms)})${message ? `: ${message}` : ""}`);
      for (const text of notes) say(`      ${text}`);
      for (const file of screenshots) say(`      screenshot: ${join(outDir, file)}`);
    }
  } finally {
    await closeApp().catch((error) => note(`close failed: ${redactError(error)}`));
  }

  const failed = results.filter((result) => result.status === "fail").length;
  const passed = results.filter((result) => result.status === "pass").length;
  const skipped = results.filter((result) => result.status === "skipped").length;
  const totalMs = Date.now() - runStart;
  say(`live: ${failed === 0 ? "ok" : "FAILED"} - ${passed} passed, ${failed} failed, ${skipped} skipped in ${seconds(totalMs)}`);
  try {
    mkdirSync(outDir, { recursive: true });
    writeFileSync(
      join(outDir, "report.json"),
      JSON.stringify({ checklist: checklist.name, startedAt: new Date(runStart).toISOString(), totalMs, results }, null, 2),
    );
    say(`live: report ${join(outDir, "report.json")}`);
  } catch {
    // the console summary above is the primary result
  }
  return failed === 0 ? 0 : 1;
}

main().then(
  (code) => process.exit(code),
  (error) => {
    console.error(`live: FAILED - ${redactError(error)}`);
    process.exit(2);
  },
);
