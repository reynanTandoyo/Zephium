import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { sanitizeMailHtml } from "../sanitize";
import type { SanitizeRequest } from "../sanitize-client";

type Mode = "answer" | "throw" | "silent";

/** Stands in for the browser's worker: it answers, refuses to take a message, or never answers. */
class FakeWorker extends EventTarget {
  static made: FakeWorker[] = [];
  static mode: Mode = "answer";
  static result: (request: SanitizeRequest) => unknown = (request) =>
    sanitizeMailHtml(request.html, request.options);
  readonly posted: SanitizeRequest[] = [];
  terminated = false;

  constructor() {
    super();
    FakeWorker.made.push(this);
  }

  postMessage(request: SanitizeRequest) {
    if (FakeWorker.mode === "throw") throw new Error("DataCloneError");
    this.posted.push(request);
    if (FakeWorker.mode === "silent") return;
    setTimeout(() => {
      this.dispatchEvent(
        new MessageEvent("message", {
          data: { id: request.id, result: FakeWorker.result(request) },
        }),
      );
    }, 0);
  }

  terminate() {
    this.terminated = true;
  }
}

/** A fresh module each test, so the worker and the cache start empty. */
const load = () => import("../sanitize-client");

beforeEach(() => {
  FakeWorker.made = [];
  FakeWorker.mode = "answer";
  FakeWorker.result = (request) => sanitizeMailHtml(request.html, request.options);
  vi.resetModules();
  vi.stubGlobal("Worker", FakeWorker);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("the worker's answer is the result the reader shows", async () => {
  FakeWorker.result = () => ({ ...sanitizeMailHtml("<p>x</p>"), html: "<p>from worker</p>" });
  const { sanitizeAsync } = await load();
  const out = await sanitizeAsync("<p>x</p>", {}, "a1/INBOX/1");
  expect(out?.html).toBe("<p>from worker</p>");
  expect(FakeWorker.made).toHaveLength(1);
  expect(FakeWorker.made[0]!.posted).toHaveLength(1);
});

test("a worker that refuses the message falls back to the main-thread sanitiser", async () => {
  FakeWorker.mode = "throw";
  const { sanitizeAsync } = await load();
  const html = "<p>Hello <b>there</b></p>";
  expect(await sanitizeAsync(html, {}, "a1/INBOX/2")).toEqual(sanitizeMailHtml(html));
});

test("an answer for a message that a newer one has replaced is dropped", async () => {
  const { sanitizeAsync } = await load();
  const first = sanitizeAsync("<p>one</p>", {}, "a1/INBOX/1");
  const second = sanitizeAsync("<p>two</p>", {}, "a1/INBOX/2");
  expect(await first).toBeNull();
  expect((await second)?.html).toBe(sanitizeMailHtml("<p>two</p>").html);
});

test("the same message with the same images is cleaned once and then answered from the cache", async () => {
  const { sanitizeAsync } = await load();
  const remote = new Map([["https://example.test/a.png", "data:image/png;base64,AA=="]]);
  const first = await sanitizeAsync("<p>same</p>", { remoteImages: remote }, "a1/INBOX/3");
  const again = await sanitizeAsync("<p>same</p>", { remoteImages: new Map(remote) }, "a1/INBOX/3");
  expect(again).toBe(first);
  expect(FakeWorker.made[0]!.posted).toHaveLength(1);
});

test("the same key with different markup is cleaned again, not answered from the cache", async () => {
  const { sanitizeAsync } = await load();
  const before = await sanitizeAsync("<p>first</p>", {}, "a1/INBOX/6");
  const after = await sanitizeAsync("<p>second</p>", {}, "a1/INBOX/6");
  expect(after?.html).toBe(sanitizeMailHtml("<p>second</p>").html);
  expect(before?.html).not.toBe(after?.html);
  expect(FakeWorker.made[0]!.posted).toHaveLength(2);
});

test("a worker that does not answer within three seconds is given up, and the main thread cleans", async () => {
  vi.useFakeTimers();
  FakeWorker.mode = "silent";
  const { sanitizeAsync } = await load();
  const html = "<p>slow</p>";
  const pending = sanitizeAsync(html, {}, "a1/INBOX/4");
  await vi.advanceTimersByTimeAsync(3_000);
  expect(await pending).toEqual(sanitizeMailHtml(html));
  expect(FakeWorker.made[0]!.terminated).toBe(true);
});

test("without a Worker the main thread cleans the message at once", async () => {
  vi.stubGlobal("Worker", undefined);
  const { sanitizeAsync } = await load();
  const html = "<p>plain</p>";
  expect(await sanitizeAsync(html, {}, "a1/INBOX/5")).toEqual(sanitizeMailHtml(html));
  expect(FakeWorker.made).toHaveLength(0);
});

test("clearSanitizeCache drops cached HTML and terminates the idle worker", async () => {
  const { sanitizeAsync, clearSanitizeCache } = await load();
  await sanitizeAsync("<p>cached</p>", {}, "a1/INBOX/7");
  expect(FakeWorker.made).toHaveLength(1);
  expect(FakeWorker.made[0]!.terminated).toBe(false);

  clearSanitizeCache();
  expect(FakeWorker.made[0]!.terminated).toBe(true);

  await sanitizeAsync("<p>cached</p>", {}, "a1/INBOX/7");
  expect(FakeWorker.made).toHaveLength(2);
  expect(FakeWorker.made[1]!.posted).toHaveLength(1);
});
