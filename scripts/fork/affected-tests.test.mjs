// Fork-owned (T-1183). node --test scripts/fork/affected-tests.test.mjs
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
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

test("styles, configuration, catalogs and test support are not narrowed", () => {
  for (const path of [
    "frame/src/styles/a.css",
    "frame/vitest.config.ts",
    "frame/messages/en.json",
    "frame/src/shared/testing/a.ts",
  ]) {
    assert.ok(affectedTests(frame, [path]).whole, path);
  }
});
