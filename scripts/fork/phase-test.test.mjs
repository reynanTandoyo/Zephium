// node --test scripts/fork/phase-test.test.mjs
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { parse, report } from "./phase-js.mjs";
import { covered, readSteps } from "./phase-test.mjs";

const steps = readSteps(
  [
    "PHASE-STEP rust:zephium-mail:lib:search::tests ok 1.2",
    "PHASE-STEP rust:zephium-mail:test:live skipped 0",
    "PHASE-STEP js:frame/src/a.test.ts ok 3",
    "PHASE-STEP js:frame/src/b.component.test.ts failed 9.1",
    "  PHASE-STEP js:frame/src/c.test.ts ok 1",
  ].join("\r\n"),
);

test("reads only whole step lines", () => {
  assert.equal(steps.size, 4);
  assert.equal(steps.get("js:frame/src/b.component.test.ts"), "failed");
});

test("a crate check is covered only when none of its tests was left out", () => {
  assert.equal(covered("cargo test -p zephium-mail --lib --locked search", steps), true);
  assert.equal(covered("cargo test -p zephium-mail --locked", steps), false);
  assert.equal(covered("cargo test -p zephium-calendar --locked", steps), false);
});

test("a frame check is covered only when every file it names passed", () => {
  const run = "pnpm --dir frame exec vitest run --project";
  assert.equal(covered(`${run} unit src/a.test.ts`, steps), true);
  assert.equal(covered(`${run} unit src/a.test.ts src/d.test.ts`, steps), false);
  assert.equal(covered(`${run} component src/b.component.test.ts`, steps), false);
  assert.equal(covered(`${run} unit src/features/mail`, steps), false);
  assert.equal(covered("phase test-changed --dry-run", steps), false);
});

test("tells Vitest files from files for Node's own test runner", () => {
  const root = mkdtempSync(join(tmpdir(), "phase-js-"));
  try {
    mkdirSync(join(root, "frame/src"), { recursive: true });
    writeFileSync(join(root, "frame/src/a.test.ts"), "");
    const line = (file) => ["vitest", "run", file, "--reporter=json", "--outputFile=C:\\out dir\\js.json"];
    assert.deepEqual(parse(line("src\\a.test.ts"), root), { file: "src/a.test.ts", report: "C:\\out dir\\js.json", vitest: true });
    assert.equal(parse(line("scripts/ci/b.test.mjs"), root).vitest, false);
    assert.throws(() => parse(["vitest", "run", "src/a.test.ts"], root));
    assert.throws(() => parse([...line("src/a.test.ts"), "src/b.test.ts"], root));
  } finally {
    rmSync(root, { recursive: true });
  }
});

test("a failed file is reported as failed", () => {
  assert.equal(report("x", false, 1, 2).testResults[0].status, "failed");
  assert.equal(report("x", true, 1, 2).testResults[0].status, "passed");
});
