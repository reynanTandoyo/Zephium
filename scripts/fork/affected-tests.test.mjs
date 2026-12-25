// Fork-owned (T-1183). node --test scripts/fork/affected-tests.test.mjs
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { affectedTests } from "./affected-tests.mjs";

const frame = mkdtempSync(join(tmpdir(), "affected-"));
after(() => rmSync(frame, { recursive: true, force: true }));

const fixture = {
  "src/domain/a/a.ts": "export const a = 1;",
  "src/domain/a/index.ts": 'export * from "./a";',
  "src/domain/a/types.ts": "export type T = 1;",
  "src/domain/a/lazy.ts": "export default 1;",
  "src/features/x/x.ts": 'import { a } from "$domain/a";\nimport type {\n  T,\n} from "$domain/a/types";',
  "src/features/x/lazy.ts": 'export const load = () => import("$domain/a/lazy");',
  "src/features/x/tests/alias.component.test.ts": 'import "../x";',
  "src/features/x/tests/lazy.component.test.ts": 'import "../lazy";',
  "src/features/y/y.ts": "export const y = 1;",
  "src/features/y/tests/helper.ts": "export const h = 1;",
  "src/features/y/tests/mock.component.test.ts": 'vi.mock("../y", () => ({}));',
  "src/features/y/tests/helper.component.test.ts": 'import { h } from "./helper";',
  "src/shared/ipc/bindings.ts": "export const b = 1;",
  "src/shared/ipc/tests/own.component.test.ts": 'import "../bindings";',
  "src/features/z/tests/z.component.test.ts": 'import "$shared/ipc/bindings";',
};
for (const [path, text] of Object.entries(fixture)) {
  mkdirSync(dirname(join(frame, path)), { recursive: true });
  writeFileSync(join(frame, path), text);
}
const select = (...changed) => affectedTests(frame, changed.map((path) => `frame/${path}`)).tests;
const alias = "src/features/x/tests/alias.component.test.ts";

test("follows aliases, index.ts and relative paths", () => {
  assert.deepEqual(select("src/domain/a/a.ts"), [alias]);
});

test("follows a dynamic import", () => {
  assert.deepEqual(select("src/domain/a/lazy.ts"), ["src/features/x/tests/lazy.component.test.ts"]);
});

test("ignores a type import", () => {
  assert.deepEqual(select("src/domain/a/types.ts"), []);
});

test("counts a vi.mock path", () => {
  assert.deepEqual(select("src/features/y/y.ts"), ["src/features/y/tests/mock.component.test.ts"]);
});

test("selects a changed test itself and the tests of a helper", () => {
  assert.deepEqual(select(alias), [alias]);
  assert.deepEqual(select("src/features/y/tests/helper.ts"), [
    "src/features/y/tests/helper.component.test.ts",
  ]);
});

test("a registry selects only its own tests", () => {
  const result = affectedTests(frame, ["frame/src/shared/ipc/bindings.ts"]);
  assert.deepEqual(result.tests, ["src/shared/ipc/tests/own.component.test.ts"]);
  assert.equal(result.notes.length, 1);
});

test("styles, configuration, uncompared catalogs and test support are not narrowed", () => {
  for (const path of [
    "frame/src/styles/a.css",
    "frame/vitest.config.ts",
    "frame/messages/en.json",
    "frame/src/shared/testing/a.ts",
  ]) {
    assert.ok(affectedTests(frame, [path]).whole, path);
  }
});

const catalog = (messages) => {
  mkdirSync(join(frame, "messages"), { recursive: true });
  writeFileSync(join(frame, "messages/en.json"), JSON.stringify(messages));
};
const compare = (before) =>
  affectedTests(frame, ["frame/messages/en.json"], { readBase: () => before });

test("a catalog selects the tests of the files that name a changed key", () => {
  writeFileSync(join(frame, "src/features/y/y.ts"), "export const y = m.new_tab();");
  writeFileSync(join(frame, "src/features/x/x.ts"), "export const x = m.new_tab_long();");
  const mock = ["src/features/y/tests/mock.component.test.ts"];
  const before = { new_tab: "New tab", new_tab_long: "Long" };
  for (const now of [
    { ...before, new_tab: "Tab" },
    { new_tab_long: "Long" },
  ]) {
    catalog(now);
    assert.deepEqual(compare(JSON.stringify(before)).tests, mock);
  }
  catalog(before);
  assert.deepEqual(compare(JSON.stringify({ new_tab_long: "Long" })).tests, mock);
  assert.deepEqual(compare(JSON.stringify(before)).tests, []);
});

test("a catalog that cannot be read or parsed is not narrowed", () => {
  catalog({});
  assert.ok(compare("{").whole);
  writeFileSync(join(frame, "messages/en.json"), "{");
  assert.ok(compare("{}").whole);
  rmSync(join(frame, "messages/en.json"));
  assert.ok(compare("{}").whole);
});

// Runs Get-VitestFailedFiles of phase-test.ps1 on the given output lines.
function failedFiles(lines) {
  const script = fileURLToPath(new URL("./phase-test.ps1", import.meta.url));
  const command = `
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($env:SCRIPT, [ref]$null, [ref]$null)
    $fn = $ast.Find({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Get-VitestFailedFiles' }, $true)
    . ([scriptblock]::Create($fn.Extent.Text))
    $root = 'C:/repo'
    Get-VitestFailedFiles 'none.json' @($env:LINES | ConvertFrom-Json)`;
  const output = execFileSync("pwsh", ["-NoProfile", "-Command", command], {
    encoding: "utf8",
    env: { ...process.env, SCRIPT: script, LINES: JSON.stringify(lines) },
  });
  return output.split(/\r?\n/).filter(Boolean);
}

test("unhandled errors name the files to rerun", { skip: process.platform !== "win32" }, () => {
  const caught = (count) => `Vitest caught ${count} unhandled errors during the test run.`;
  const origin = (file) => `This error originated in "${file}" test file. It doesn't mean`;
  const a = "src/features/x/a.component.test.ts";
  const b = "src/features/x/b.component.test.ts";
  assert.deepEqual(failedFiles([caught(2), origin(a), origin(`C:/repo/frame/${b}`)]), [a, b]);
  assert.deepEqual(failedFiles([caught(1), origin(a), ` FAIL  ${b} > x`]), [b, a].sort());
  assert.deepEqual(failedFiles([caught(2), origin(a), ` FAIL  ${b} > x`]), []);
  assert.deepEqual(failedFiles([caught(1)]), []);
});

// Runs Split-VitestFiles of phase-test.ps1; reports are file paths.
function splitFiles(files, reports = []) {
  const script = fileURLToPath(new URL("./phase-test.ps1", import.meta.url));
  const command = `
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($env:SCRIPT, [ref]$null, [ref]$null)
    $fn = $ast.Find({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Split-VitestFiles' }, $true)
    . ([scriptblock]::Create($fn.Extent.Text))
    $in = $env:INPUT_JSON | ConvertFrom-Json
    $groups = Split-VitestFiles $in.files $in.reports 'C:\\repo\\frame'
    ConvertTo-Json -InputObject $groups -Depth 3 -Compress`;
  const output = execFileSync("pwsh", ["-NoProfile", "-Command", command], {
    encoding: "utf8",
    env: { ...process.env, SCRIPT: script, INPUT_JSON: JSON.stringify({ files, reports }) },
  });
  return JSON.parse(output);
}

const specs = (count) =>
  Array.from({ length: count }, (_, i) => `src/features/x/t${String(i).padStart(2, "0")}.component.test.ts`);

test("a large folder splits into two balanced halves", { skip: process.platform !== "win32" }, () => {
  const files = specs(21);
  assert.deepEqual(splitFiles(files.slice(0, 20)), [files.slice(0, 20)]);

  // Without a report every file weighs the same.
  const even = splitFiles(files, ["none.json"]);
  assert.equal(even.length, 2);
  assert.deepEqual(even.flat().sort(), files);
  assert.ok(Math.abs(even[0].length - even[1].length) <= 1);

  const dir = mkdtempSync(join(tmpdir(), "split-"));
  after(() => rmSync(dir, { recursive: true, force: true }));
  const report = join(dir, "report.json");
  const broken = join(dir, "broken.json");
  writeFileSync(broken, "{");
  // One file of 200 s: it gets a half that holds far fewer files.
  writeFileSync(report, JSON.stringify({ testResults: [{ name: `C:/repo/frame/${files[20]}`, startTime: 1000, endTime: 201000 }] }));
  const timed = splitFiles(files, [broken, report]);
  assert.deepEqual(timed.flat().sort(), files);
  assert.equal(timed[0][0], files[20]);
  // 208 s against 20 files of 8 s: all others go into the second half.
  assert.equal(timed[0].length, 1);
  assert.equal(timed[1].length, 20);
});
