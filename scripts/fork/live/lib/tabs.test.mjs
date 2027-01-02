// Offline tests: node --test scripts/fork/live/lib
import assert from "node:assert/strict";
import { test } from "node:test";
import { newTabOf, settledTabIds } from "./tabs.mjs";

const own = { id: "a", url: "" };
const maps = { id: "b", url: "https://www.google.com/maps/@1,2" };
const qa = { id: "c", url: "http://127.0.0.1:5000/?self=1" };

test("newTabOf never takes a tab of the person that was drawn late", () => {
  const address = "http://127.0.0.1:5000/";
  assert.equal(newTabOf([own, maps], new Set(), address), undefined);
  assert.equal(newTabOf([own, maps, qa], new Set(), address), qa);
  assert.equal(newTabOf([own, maps, qa], new Set(["c"]), address), undefined);
  assert.equal(newTabOf([own, maps, qa], new Set(), "not an address"), undefined);
});

test("settledTabIds waits until the sidebar is drawn", async () => {
  const views = [[], [own], [own, maps]];
  const list = async () => (views.length > 1 ? views.shift() : views[0]);
  const ids = await settledTabIds(list, { stepMs: 1, steps: 3 });
  assert.deepEqual([...ids], ["a", "b"]);
  await assert.rejects(settledTabIds(async () => [], { stepMs: 1, limitMs: 20 }), /did not settle/);
});
