import { expect, test, vi } from "vitest";
import { mapBounded, retryBusy } from "../fan-out";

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
