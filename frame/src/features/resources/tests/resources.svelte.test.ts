import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ResourcesResponse, ResourcesView } from "$shared/ipc/bindings";
import { SAMPLE_EVERY } from "../lib/resources.svelte";

const native = vi.hoisted(() => ({
  resourcesSample: vi.fn(),
  resourcesStop: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings(native);
});

const view = (memory: number): ResourcesView => ({
  total: { cpu_percent: 1, memory_bytes: memory, gpu_percent: null, gpu_memory_bytes: null },
  groups: [],
  gpu_available: true,
});
const ok = (memory: number): ResourcesResponse => ({ status: "ok", view: view(memory) });

beforeEach(() => {
  vi.useFakeTimers();
  vi.resetModules();
  native.resourcesSample.mockReset();
  native.resourcesStop.mockReset();
  native.resourcesStop.mockResolvedValue(undefined);
});
afterEach(() => {
  vi.useRealTimers();
});

const load = () => import("../lib/resources.svelte");

it("samples at once and then at every interval while retained", async () => {
  native.resourcesSample.mockResolvedValue(ok(10));
  const resources = await load();
  expect(resources.status()).toBe("idle");
  resources.retain();
  expect(resources.status()).toBe("measuring");
  expect(native.resourcesSample).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(resources.status()).toBe("ready");
  expect(resources.view()?.total.memory_bytes).toBe(10);
  await vi.advanceTimersByTimeAsync(SAMPLE_EVERY);
  expect(native.resourcesSample).toHaveBeenCalledTimes(2);
  await vi.advanceTimersByTimeAsync(2 * SAMPLE_EVERY);
  expect(native.resourcesSample).toHaveBeenCalledTimes(4);
  resources.release();
});

it("keeps polling for a second view and stops only on the last release", async () => {
  native.resourcesSample.mockResolvedValue(ok(1));
  const resources = await load();
  resources.retain();
  resources.retain();
  resources.release();
  expect(native.resourcesStop).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(SAMPLE_EVERY);
  const asked = native.resourcesSample.mock.calls.length;
  expect(asked).toBeGreaterThan(1);
  resources.release();
  expect(native.resourcesStop).toHaveBeenCalledOnce();
  expect(resources.status()).toBe("idle");
  expect(resources.view()).toBeNull();
  await vi.advanceTimersByTimeAsync(5000);
  expect(native.resourcesSample).toHaveBeenCalledTimes(asked);
});

it("never stacks a second sample while one is in flight", async () => {
  native.resourcesSample.mockReturnValue(new Promise(() => {}));
  const resources = await load();
  resources.retain();
  await vi.advanceTimersByTimeAsync(2500);
  expect(native.resourcesSample).toHaveBeenCalledTimes(1);
  resources.release();
});

it("Unsupported ends the polling and says so", async () => {
  native.resourcesSample.mockResolvedValue({ status: "unsupported" });
  const resources = await load();
  resources.retain();
  await vi.advanceTimersByTimeAsync(1);
  expect(resources.status()).toBe("unsupported");
  await vi.advanceTimersByTimeAsync(5000);
  expect(native.resourcesSample).toHaveBeenCalledTimes(1);
  resources.release();
  expect(native.resourcesStop).toHaveBeenCalledOnce();
});

it("Busy keeps the last numbers, and three failures in a row say it cannot read", async () => {
  native.resourcesSample.mockResolvedValueOnce(ok(7)).mockResolvedValueOnce({ status: "busy" });
  const resources = await load();
  resources.retain();
  await vi.advanceTimersByTimeAsync(1);
  await vi.advanceTimersByTimeAsync(SAMPLE_EVERY);
  expect(resources.status()).toBe("ready");
  expect(resources.view()?.total.memory_bytes).toBe(7);
  native.resourcesSample.mockResolvedValue({ status: "unavailable" });
  await vi.advanceTimersByTimeAsync(2 * SAMPLE_EVERY);
  expect(resources.status()).toBe("ready");
  await vi.advanceTimersByTimeAsync(SAMPLE_EVERY);
  expect(resources.status()).toBe("failed");
  expect(resources.view()?.total.memory_bytes).toBe(7);
  native.resourcesSample.mockResolvedValue(ok(8));
  await vi.advanceTimersByTimeAsync(SAMPLE_EVERY);
  expect(resources.status()).toBe("ready");
  resources.release();
});

it("a reply that arrives after the release is ignored", async () => {
  let answer: (response: ResourcesResponse) => void = () => {};
  native.resourcesSample.mockReturnValue(new Promise((resolve) => (answer = resolve)));
  const resources = await load();
  resources.retain();
  resources.release();
  answer(ok(99));
  await vi.advanceTimersByTimeAsync(10);
  expect(resources.view()).toBeNull();
  expect(resources.status()).toBe("idle");
});

it("measuring again after a close starts from nothing", async () => {
  native.resourcesSample.mockResolvedValue(ok(5));
  const resources = await load();
  resources.retain();
  await vi.advanceTimersByTimeAsync(1);
  resources.release();
  resources.retain();
  expect(resources.view()).toBeNull();
  expect(resources.status()).toBe("measuring");
  resources.release();
});
