import { expect, test, vi } from "vitest";
import { mapBounded, mapBoundedByKey, retryBusy } from "../fan-out";

test("mapBounded keeps the order of the results and never runs more than the limit", async () => {
  let running = 0;
  let most = 0;
  const results = await mapBounded([5, 1, 4, 2, 3, 0], 2, async (value, index) => {
    running += 1;
    most = Math.max(most, running);
    await new Promise((resolve) => setTimeout(resolve, value));
    running -= 1;
    return `${index}:${value}`;
  });
  expect(results).toEqual(["0:5", "1:1", "2:4", "3:2", "4:3", "5:0"]);
  expect(most).toBe(2);
});

test("mapBounded starts the items in their order and handles nothing and odd limits", async () => {
  const started: number[] = [];
  await mapBounded([1, 2, 3], 1, async (value) => {
    started.push(value);
  });
  expect(started).toEqual([1, 2, 3]);
  expect(await mapBounded([], 4, async () => 1)).toEqual([]);
  // A limit below one still makes progress, one at a time.
  expect(await mapBounded([1, 2], 0, async (value) => value * 2)).toEqual([2, 4]);
});

test("retryBusy retries only a busy answer and returns the first other one", async () => {
  const request = vi
    .fn()
    .mockResolvedValueOnce({ ok: false, error: "busy" })
    .mockResolvedValueOnce({ ok: true, value: 7 });
  expect(await retryBusy(request, undefined, 3, 0)).toEqual({ ok: true, value: 7 });
  expect(request).toHaveBeenCalledTimes(2);

  const refused = vi.fn().mockResolvedValue({ ok: false, error: "server_rejected" });
  expect(await retryBusy(refused, undefined, 3, 0)).toEqual({
    ok: false,
    error: "server_rejected",
  });
  expect(refused).toHaveBeenCalledTimes(1);
});

test("retryBusy gives the last busy answer back after its retries", async () => {
  const request = vi.fn().mockResolvedValue({ ok: false, error: "busy" });
  expect(await retryBusy(request, undefined, 2, 0)).toEqual({ ok: false, error: "busy" });
  expect(request).toHaveBeenCalledTimes(3);
});

test("retryBusy stops waiting when the signal aborts", async () => {
  const controller = new AbortController();
  const request = vi.fn().mockResolvedValue({ ok: false, error: "busy" });
  const answer = retryBusy(request, controller.signal, 3, 10_000);
  await vi.waitFor(() => expect(request).toHaveBeenCalledTimes(1));
  controller.abort();
  expect(await answer).toEqual({ ok: "aborted" });
  expect(request).toHaveBeenCalledTimes(1);

  const aborted = new AbortController();
  aborted.abort();
  expect(await retryBusy(request, aborted.signal, 3, 0)).toEqual({ ok: "aborted" });
});

const keyOf = (item: string) => item.split(":")[0] ?? "";

test("mapBoundedByKey runs one item per key at a time, keys side by side, in order (T-777)", async () => {
  const items = ["a:1", "b:1", "a:2", "c:1", "a:3", "b:2"];
  const running = new Map<string, number>();
  let mostPerKey = 0;
  let mostOverall = 0;
  let overall = 0;
  const started: string[] = [];
  const results = await mapBoundedByKey(items, 2, keyOf, async (item, index) => {
    const key = keyOf(item);
    started.push(item);
    running.set(key, (running.get(key) ?? 0) + 1);
    overall += 1;
    mostPerKey = Math.max(mostPerKey, running.get(key) ?? 0);
    mostOverall = Math.max(mostOverall, overall);
    await new Promise((resolve) => setTimeout(resolve, 2));
    running.set(key, (running.get(key) ?? 1) - 1);
    overall -= 1;
    return `${index}=${item}`;
  });
  expect(results).toEqual(["0=a:1", "1=b:1", "2=a:2", "3=c:1", "4=a:3", "5=b:2"]);
  expect(mostPerKey).toBe(1);
  expect(mostOverall).toBe(2);
  // One key's items start in their order.
  expect(started.filter((item) => item.startsWith("a:"))).toEqual(["a:1", "a:2", "a:3"]);
  expect(await mapBoundedByKey([], 4, keyOf, async () => 1)).toEqual([]);
});

test("mapBoundedByKey with one key never runs two at once, whatever the limit (T-777)", async () => {
  let running = 0;
  let most = 0;
  const oneKey = () => "one";
  await mapBoundedByKey([1, 2, 3, 4], 4, oneKey, async () => {
    running += 1;
    most = Math.max(most, running);
    await new Promise((resolve) => setTimeout(resolve, 1));
    running -= 1;
  });
  expect(most).toBe(1);
});
