// Starts, finds and closes the installed Zephium Custom for live QA.
// Contract with desktop/src/qa_control.rs (T-1161, DEC-124): started with
// --qa-control, Zephium writes <profile dir>/qa-control.json =
// { frame_port, page_port, panel_port, pid } and deletes it at exit. The ports
// listen on 127.0.0.1 only; panel_port is absent from older builds.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

export const APP_EXE = process.env.ZEPHIUM_APP ?? join(process.env.LOCALAPPDATA ?? "", "Zephium", "zephium-desktop.exe");
export const PROFILE_DIR = process.env.ZEPHIUM_QA_DIR ?? join(process.env.APPDATA ?? "", "app.zephium.custom");
export const QA_FILE = join(PROFILE_DIR, "qa-control.json");
export const LOG_FILE = process.env.ZEPHIUM_LOG ?? join(PROFILE_DIR, "zephium-diagnostics.log");

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function isAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error?.code === "EPERM";
  }
}

const validPort = (value) => Number.isInteger(value) && value > 0 && value < 65536;

export function parseQaFile(text) {
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    throw new Error("qa-control.json is not valid JSON");
  }
  const { frame_port: framePort, page_port: pagePort, panel_port: panelPort, pid } = data ?? {};
  if (!validPort(framePort)) throw new Error("qa-control.json: frame_port is missing or not a port");
  if (!validPort(pagePort)) throw new Error("qa-control.json: page_port is missing or not a port");
  if (!Number.isInteger(pid) || pid <= 0) throw new Error("qa-control.json: pid is missing");
  if (panelPort === undefined) return { framePort, pagePort, pid };
  if (!validPort(panelPort)) throw new Error("qa-control.json: panel_port is not a port");
  return { framePort, pagePort, panelPort, pid };
}

/** Process ids of the installed Zephium Custom (not the dev build, which has the same exe name). */
export function installedPids() {
  const script =
    "Get-CimInstance Win32_Process -Filter \"Name='zephium-desktop.exe'\" | " +
    "Where-Object { $_.ExecutablePath -eq $env:ZEPHIUM_QA_EXE } | ForEach-Object { $_.ProcessId }";
  try {
    const out = execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", script], {
      encoding: "utf8",
      env: { ...process.env, ZEPHIUM_QA_EXE: APP_EXE },
      stdio: ["ignore", "pipe", "ignore"],
    });
    return out.split(/\s+/).filter(Boolean).map(Number).filter(Number.isInteger);
  } catch {
    return [];
  }
}

function taskkill(pid, force) {
  try {
    execFileSync("taskkill.exe", ["/PID", String(pid), ...(force ? ["/F", "/T"] : [])], { stdio: "ignore" });
  } catch {
    // already gone or refused; the caller checks liveness
  }
}

/** Closes a process gently (window close), then by force after `graceMs`. */
export async function closePid(pid, graceMs = 15_000) {
  if (!isAlive(pid)) return "already-gone";
  taskkill(pid, false);
  const deadline = Date.now() + graceMs;
  while (isAlive(pid) && Date.now() < deadline) await sleep(300);
  if (!isAlive(pid)) return "closed";
  taskkill(pid, true);
  const forced = Date.now() + 5_000;
  while (isAlive(pid) && Date.now() < forced) await sleep(200);
  return isAlive(pid) ? "still-running" : "forced";
}

export async function closeInstalled() {
  const results = [];
  for (const pid of installedPids()) results.push(await closePid(pid));
  return results;
}

async function waitForQaFile({ notBeforeMs, timeoutMs }) {
  const deadline = Date.now() + timeoutMs;
  let lastProblem = "qa-control.json was not written";
  while (Date.now() < deadline) {
    if (existsSync(QA_FILE)) {
      try {
        // A file left behind by an earlier run or crash is older than this start.
        if (statSync(QA_FILE).mtimeMs >= notBeforeMs - 1_000) {
          const info = parseQaFile(readFileSync(QA_FILE, "utf8"));
          if (isAlive(info.pid)) return info;
          lastProblem = "qa-control.json names a process that is not running";
        } else {
          lastProblem = "qa-control.json is older than this start";
        }
      } catch (error) {
        lastProblem = error.message;
      }
    }
    await sleep(500);
  }
  throw new Error(`Zephium did not report its QA control ports in ${timeoutMs} ms (${lastProblem})`);
}

/**
 * Starts Zephium Custom with --qa-control (after closing a running one), or,
 * with `attach`, takes the already running QA-control instance.
 */
export async function startApp({ attach = false, timeoutMs = 60_000, note = () => {} } = {}) {
  if (!existsSync(APP_EXE)) throw new Error("Zephium Custom is not installed (run phase run build and live-check first)");

  if (attach) {
    const info = parseQaFile(readFileSync(QA_FILE, "utf8"));
    if (!isAlive(info.pid)) throw new Error("attach: qa-control.json names a process that is not running");
    note("attached to the running QA-control instance");
    return { ...info, startedAtMs: statSync(QA_FILE).mtimeMs, attached: true };
  }

  const closed = await closeInstalled();
  if (closed.length) note(`closed ${closed.length} running Zephium process(es) first: ${closed.join(",")}`);
  if (closed.includes("still-running")) throw new Error("a running Zephium could not be closed");

  const startedAtMs = Date.now();
  const child = spawn(APP_EXE, ["--qa-control"], { detached: true, stdio: "ignore", windowsHide: false });
  child.unref();
  let spawnError = null;
  child.on("error", (error) => {
    spawnError = error;
  });
  const info = await waitForQaFile({ notBeforeMs: startedAtMs, timeoutMs });
  if (spawnError) throw spawnError;
  note(`started with --qa-control, pid ${info.pid}`);
  return { ...info, startedAtMs, attached: false };
}
