// Offline tests of the pure parts of the live QA runner: node --test scripts/fork/live/lib
import assert from "node:assert/strict";
import { test } from "node:test";
import { parseQaFile } from "./app.mjs";
import { normalizeChecklist } from "./checklist.mjs";
import { findProblems, matches, parseLine, sessionLines } from "./log.mjs";
import { redact, redactError } from "./redact.mjs";
import { locate } from "./ui.mjs";

const line = (ts, pid, text) => `ts_ms=${ts} session=1797633652207-${pid} ${text}`;

test("parseLine reads ts, pid and message, and rejects other text", () => {
  const parsed = parseLine(line(10, 4242, "downloads: boost finished"));
  assert.deepEqual([parsed.tsMs, parsed.pid, parsed.message], [10, 4242, "downloads: boost finished"]);
  assert.equal(parseLine("not a log line"), null);
});

test("sessionLines keeps only this pid and lines since the mark", () => {
  const text = [line(10, 1, "old"), line(20, 2, "other process"), line(30, 1, "new"), "junk"].join("\r\n");
  assert.deepEqual(sessionLines(text, 1, 15).map((l) => l.message), ["new"]);
  assert.deepEqual(sessionLines(text, 1).map((l) => l.message), ["old", "new"]);
});

test("matches takes a substring or a RegExp", () => {
  assert.ok(matches("boost", "downloads: boost finished"));
  assert.ok(matches(/qa: control on port=\d+/, "qa: control on port=51234"));
  assert.ok(!matches("panic", "all fine"));
});

test("findProblems flags panics and addresses, honours allow and strict", () => {
  const lines = sessionLines(
    [
      line(1, 1, "thread main panicked at x"),
      line(2, 1, "fetch https://example.com/a?token=1"),
      line(3, 1, "mail: sync failed (kind=imap)"),
      line(4, 1, "calendar: ok"),
    ].join("\n"),
    1,
  );
  assert.equal(findProblems(lines).length, 2);
  assert.equal(findProblems(lines, { strict: true }).length, 3);
  assert.equal(findProblems(lines, { allow: [/panicked at x/] }).length, 1);
  assert.equal(findProblems(lines, { deny: ["calendar"] }).length, 3);
});

test("redact removes addresses and secret values", () => {
  const text = redact("open https://user@example.com/path?q=1 token=abc123 password: hunter2");
  assert.ok(!text.includes("example.com") && !text.includes("abc123") && !text.includes("hunter2"));
  assert.ok(text.includes("<address>") && text.includes("<hidden>"));
  assert.ok(!redactError(new Error("goto http://localhost:1420/x\n  waiting")).includes("localhost"));
});

test("parseQaFile validates the T-1161 contract", () => {
  assert.deepEqual(parseQaFile('{"frame_port":51000,"page_port":51001,"pid":77}'), {
    framePort: 51000,
    pagePort: 51001,
    pid: 77,
  });
  assert.deepEqual(parseQaFile('{"frame_port":51000,"page_port":51001,"panel_port":51002,"pid":77}'), {
    framePort: 51000,
    pagePort: 51001,
    panelPort: 51002,
    pid: 77,
  });
  assert.throws(() => parseQaFile('{"frame_port":1,"page_port":2,"panel_port":0,"pid":1}'), /panel_port/);
  assert.throws(() => parseQaFile("nope"), /not valid JSON/);
  assert.throws(() => parseQaFile('{"frame_port":0,"page_port":1,"pid":1}'), /frame_port/);
  assert.throws(() => parseQaFile('{"frame_port":1,"page_port":70000,"pid":1}'), /page_port/);
  assert.throws(() => parseQaFile('{"frame_port":1,"page_port":2}'), /pid/);
});

test("normalizeChecklist accepts named and default exports and refuses malformed ones", () => {
  const run = () => {};
  assert.equal(normalizeChecklist({ name: "a", checks: [{ name: "x", run }] }).name, "a");
  assert.equal(normalizeChecklist({ default: { checks: [{ name: "x", run }] } }).name, "checklist");
  assert.throws(() => normalizeChecklist({ checks: [] }), /no checks/);
  assert.throws(() => normalizeChecklist({ checks: [{ name: "x" }] }), /name and a run/);
  assert.throws(() => normalizeChecklist({ checks: [{ name: "x", run }, { name: "x", run }] }), /duplicate/);
});

test("locate maps target forms to Playwright locators", () => {
  const calls = [];
  const locator = (name) => ({ nth: (n) => ({ via: `${name}.nth(${n})` }), first: () => ({ via: `${name}.first` }), via: name });
  const page = {
    getByRole: (role, options) => (calls.push(["role", role, options.name]), locator("role")),
    getByText: (text) => (calls.push(["text", text]), locator("text")),
    getByLabel: (label) => (calls.push(["label", label]), locator("label")),
    getByTestId: (id) => (calls.push(["testId", id]), locator("testId")),
    getByPlaceholder: (p) => (calls.push(["placeholder", p]), locator("placeholder")),
    locator: (css) => (calls.push(["css", css]), locator("css")),
  };
  locate(page, "button:Settings");
  locate(page, "Settings");
  locate(page, "Back to browsing: now"); // unknown role prefix is plain text
  locate(page, { role: "tab", name: "General" });
  locate(page, { testId: "x" });
  assert.equal(locate(page, "Settings", { first: true }).via, "text.first");
  assert.equal(locate(page, "Settings", { nth: 2 }).via, "text.nth(2)");
  assert.deepEqual(calls.slice(0, 5), [
    ["role", "button", "Settings"],
    ["text", "Settings"],
    ["text", "Back to browsing: now"],
    ["role", "tab", "General"],
    ["testId", "x"],
  ]);
  assert.throws(() => locate(page, 42), /unknown target/);
});
