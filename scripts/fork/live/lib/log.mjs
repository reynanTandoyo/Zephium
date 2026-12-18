// Diagnostics log checks for one Zephium session. Lines look like
//   ts_ms=1797634029555 session=1797633652207-12944 downloads: boost finished
// where the session id ends with the pid of the process that wrote it
// (the same convention scripts/fork/phase-live-check.ps1 uses).
import { closeSync, fstatSync, openSync, readSync } from "node:fs";
import { redact } from "./redact.mjs";

const LINE = /^ts_ms=(\d+) session=(\d+)-(\d+) (.*)$/;
const TAIL_BYTES = 8 * 1024 * 1024;

export const DEFAULT_DENY = [/panic/i, /\bpanicked\b/i];
// Extra patterns used by log.clean({ strict: true }).
export const STRICT_DENY = [/\berror\b/i, /\bfailed\b/i, /\bok=false\b/i, /\bfatal\b/i];

export function parseLine(line) {
  const match = LINE.exec(line);
  if (!match) return null;
  return { tsMs: Number(match[1]), pid: Number(match[3]), message: match[4], raw: line };
}

/** Lines written by process `pid` at or after `sinceMs`. */
export function sessionLines(text, pid, sinceMs = 0) {
  const out = [];
  for (const raw of text.split(/\r?\n/)) {
    if (!raw) continue;
    const parsed = parseLine(raw);
    if (parsed && parsed.pid === pid && parsed.tsMs >= sinceMs) out.push(parsed);
  }
  return out;
}

export function matches(pattern, text) {
  return pattern instanceof RegExp ? pattern.test(text) : text.includes(String(pattern));
}

/**
 * Lines that make a session "not clean": a panic, an address (the log must
 * never contain a browsing URL), plus caller patterns. `allow` patterns clear
 * a line again.
 */
export function findProblems(lines, { deny = [], allow = [], strict = false } = {}) {
  const denyAll = [...DEFAULT_DENY, ...(strict ? STRICT_DENY : []), ...deny];
  const problems = [];
  for (const line of lines) {
    if (allow.some((pattern) => matches(pattern, line.message))) continue;
    const reasons = [];
    if (denyAll.some((pattern) => matches(pattern, line.message))) reasons.push("denied pattern");
    if (line.message.includes("://")) reasons.push("address in line");
    if (reasons.length) problems.push({ line, reasons });
  }
  return problems;
}

function readTail(file, maxBytes = TAIL_BYTES) {
  let fd;
  try {
    fd = openSync(file, "r");
    const size = fstatSync(fd).size;
    const length = Math.min(size, maxBytes);
    const buffer = Buffer.alloc(length);
    readSync(fd, buffer, 0, length, size - length);
    return buffer.toString("utf8");
  } catch {
    return "";
  } finally {
    if (fd !== undefined) closeSync(fd);
  }
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * `log` helper for checklists. `pid` is the Zephium process of this run,
 * `sessionStartMs` the wall clock when the run started it. `since` defaults to
 * the start of the current check for expect/absent and to the session start
 * for clean.
 */
export function createLog({ file, pid, sessionStartMs }) {
  const state = { checkStartMs: sessionStartMs };
  const read = (sinceMs) => sessionLines(readTail(file), pid, sinceMs);

  const log = {
    file,
    pid,
    /** Called by the runner when a check starts. */
    beginCheck() {
      state.checkStartMs = Date.now() - 50;
    },
    /** Wall clock now, to pass as `since` later. */
    mark: () => Date.now(),
    lines: (sinceMs = sessionStartMs) => read(sinceMs).map((line) => line.message),
    count: (sinceMs = sessionStartMs) => read(sinceMs).length,

    /** Wait for a line matching `pattern` (RegExp or substring). Returns the redacted line. */
    async expect(pattern, { since = state.checkStartMs, timeoutMs = 15_000, times = 1 } = {}) {
      const deadline = Date.now() + timeoutMs;
      let found = [];
      for (;;) {
        found = read(since).filter((line) => matches(pattern, line.message));
        if (found.length >= times) return redact(found[found.length - 1].message);
        if (Date.now() >= deadline) break;
        await sleep(500);
      }
      const tail = read(since).slice(-3).map((line) => redact(line.message, 160));
      throw new Error(
        `log.expect: ${found.length}/${times} lines match ${String(pattern)} within ${timeoutMs} ms; ` +
          `${read(since).length} session lines since the mark, last: ${JSON.stringify(tail)}`,
      );
    },

    /** Fail if a matching line exists since `since`. */
    absent(pattern, { since = state.checkStartMs } = {}) {
      const found = read(since).filter((line) => matches(pattern, line.message));
      if (found.length) {
        throw new Error(
          `log.absent: ${found.length} lines match ${String(pattern)}, first: ${redact(found[0].message, 160)}`,
        );
      }
    },

    /** Fail on a panic, an address or a caller `deny` pattern in this session. */
    clean({ since = sessionStartMs, deny = [], allow = [], strict = false, requireLines = true } = {}) {
      const lines = read(since);
      if (requireLines && lines.length === 0) {
        throw new Error("log.clean: this session wrote no diagnostics line");
      }
      const problems = findProblems(lines, { deny, allow, strict });
      if (problems.length) {
        const shown = problems
          .slice(0, 3)
          .map((problem) => `${problem.reasons.join("+")}: ${redact(problem.line.message, 160)}`);
        throw new Error(`log.clean: ${problems.length} problem lines of ${lines.length}: ${JSON.stringify(shown)}`);
      }
      return { lines: lines.length };
    },
  };
  return log;
}
