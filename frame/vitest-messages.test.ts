import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";
import * as m from "$shared/i18n/messages";
import { bundledMessages } from "./vitest-messages.ts";

const at = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const load = bundledMessages().load as (id: string) => { code: string } | null;
const keys = Object.keys(JSON.parse(readFileSync(at("./messages/en.json"), "utf8"))).filter(
  (key) => key !== "$schema",
);

test("the one module exports every message, rewritten as the app build does", () => {
  const code = load(at("./src/shared/i18n/messages/_index.js"))!.code;
  const exported = [...code.matchAll(/^export const (\w+) =/gmu)].map((match) => match[1]);
  expect(exported.toSorted()).toEqual(keys.toSorted());
  expect(code.match(/return translated\(\d+, inputs\) \?\? en_/gu)).toHaveLength(keys.length);
  expect(code.match(/^import /gmu)).toHaveLength(2);
  expect(code).not.toMatch(/^export \*/mu);
});

test("only the index is replaced", () => {
  expect(load(at("./src/shared/i18n/messages/new_tab.js"))).toBeNull();
  expect(load(at("./src/shared/i18n/messages.js"))).toBeNull();
});

test("tests read the messages through it", () => {
  expect(Object.keys(m)).toEqual(expect.arrayContaining(keys));
  expect(m.surface_retry()).toBe("Try again");
});
