import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";
import * as m from "$shared/i18n/messages";
import type { PageAssistBlockV1, PageAssistToolStateV1 } from "$shared/ipc/bindings";
import { TOOL_NAMES } from "../lib/tool-names";
import { loadToolNames, reasonText, retriedFailure, toolName } from "../lib/tool-text.svelte";

const catalog = JSON.parse(
  readFileSync(fileURLToPath(new URL("../../../../messages/en.json", import.meta.url)), "utf8"),
) as Record<string, string>;

/** The tool names the catalog gives a card: each `ask_tool_<name>` but the fallbacks and reasons. */
const catalogNames = Object.keys(catalog)
  .filter((key) => key.startsWith("ask_tool_"))
  .map((key) => key.slice("ask_tool_".length))
  .filter((name) => name !== "failed" && name !== "unknown" && !name.startsWith("reason_"));

const tool = (name: string, state: PageAssistToolStateV1): PageAssistBlockV1 => ({
  kind: "tool",
  tool: {
    name,
    source: "mail",
    risk: "read_private",
    label: name,
    rows: [],
    body: null,
    state,
  },
});

test("every tool in the catalog has a fixed name, and the table has no other", () => {
  expect(catalogNames.length).toBeGreaterThan(0);
  for (const name of catalogNames) {
    expect(Object.hasOwn(TOOL_NAMES, name), name).toBe(true);
  }
  expect(Object.keys(TOOL_NAMES).toSorted()).toEqual(catalogNames.toSorted());
});

test("a known tool reads its fixed name, and any other name reads as a tool to use", async () => {
  // Until the names are there the card keeps its line and claims no name.
  expect(toolName("mail_send")).toBe("\u00a0");
  await loadToolNames();
  expect(toolName("mail_send")).toBe(m.ask_tool_mail_send());
  expect(toolName("hand_off")).toBe(m.ask_tool_hand_off());
  expect(toolName("no_such_tool")).toBe(m.ask_tool_unknown());
  expect(toolName("")).toBe(m.ask_tool_unknown());
  // A name that is only a property of every object is not a tool.
  expect(toolName("constructor")).toBe(m.ask_tool_unknown());
  expect(toolName("__proto__")).toBe(m.ask_tool_unknown());
});

test("each closed reason code has its sentence, and invalid reads as argument", () => {
  expect(reasonText("private")).toBe(m.ask_tool_reason_private());
  expect(reasonText("disabled")).toBe(m.ask_tool_reason_disabled());
  expect(reasonText("argument")).toBe(m.ask_tool_reason_argument());
  expect(reasonText("invalid")).toBe(m.ask_tool_reason_argument());
  expect(reasonText("not_found")).toBe(m.ask_tool_reason_not_found());
  expect(reasonText("unavailable")).toBe(m.ask_tool_reason_unavailable());
  expect(reasonText("too_large")).toBe(m.ask_tool_reason_too_large());
});

test("no reason, an empty reason or an unknown code gives no sentence", () => {
  expect(reasonText(null)).toBeNull();
  expect(reasonText(undefined)).toBeNull();
  expect(reasonText("")).toBeNull();
  expect(reasonText("bogus")).toBeNull();
  expect(reasonText("constructor")).toBeNull();
});

test("a failed call is not drawn when the next block is the same tool", () => {
  const blocks = [tool("mail_read", "failed"), tool("mail_read", "done")];
  expect(retriedFailure(blocks, 0)).toBe(true);
  expect(retriedFailure(blocks, 1)).toBe(false);
});

test("a failed call followed by the same tool failing again is not drawn either", () => {
  const blocks = [tool("mail_read", "failed"), tool("mail_read", "failed")];
  expect(retriedFailure(blocks, 0)).toBe(true);
  expect(retriedFailure(blocks, 1)).toBe(false);
});

test("a failed call stays when the next block is another tool, text or nothing", () => {
  const text: PageAssistBlockV1 = { kind: "text", text: "Done.", cites: [] };
  expect(retriedFailure([tool("mail_read", "failed"), tool("mail_search", "done")], 0)).toBe(false);
  expect(retriedFailure([tool("mail_read", "failed"), text], 0)).toBe(false);
  expect(retriedFailure([tool("mail_read", "failed")], 0)).toBe(false);
  expect(retriedFailure([tool("mail_read", "failed")], 5)).toBe(false);
});

test("a call that did not fail is never hidden, even before the same tool", () => {
  const blocks = [tool("mail_read", "done"), tool("mail_read", "done")];
  expect(retriedFailure(blocks, 0)).toBe(false);
  expect(retriedFailure([tool("mail_read", "running"), tool("mail_read", "done")], 0)).toBe(false);
});
