import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import type { ResourcesResponse, ResourcesView } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import ResourcesBody from "../components/ResourcesBody.svelte";

const native = vi.hoisted(() => ({
  resourcesSample: vi.fn(),
  resourcesStop: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings(native);
});

const used = (cpu: number | null, memory: number, gpu: number | null = null) => ({
  cpu_percent: cpu,
  memory_bytes: memory,
  gpu_percent: gpu,
  gpu_memory_bytes: gpu === null ? null : memory / 2,
});
const MB = 1024 * 1024;

const view = (scale: number): ResourcesView => ({
  total: used(12.5 * scale, 900 * MB * scale, 3 * scale),
  gpu_available: true,
  groups: [
    { kind: "app", tab_id: null, title: null, processes: 1, usage: used(1 * scale, 100 * MB) },
    {
      kind: "interface",
      tab_id: null,
      title: null,
      processes: 3,
      usage: used(2 * scale, 200 * MB),
    },
    { kind: "gpu", tab_id: null, title: null, processes: 1, usage: used(3 * scale, 50 * MB, 3) },
    {
      kind: "tab",
      tab_id: "01TABAAAAAAAAAAAAAAAAAAAAA",
      title: "Example docs",
      processes: 1,
      usage: used(4 * scale, 300 * MB * scale),
    },
    {
      kind: "tab",
      tab_id: "01TABBBBBBBBBBBBBBBBBBBBBB",
      title: "Another page",
      processes: 2,
      usage: used(5 * scale, 250 * MB),
    },
  ],
});
const ok = (scale: number): ResourcesResponse => ({ status: "ok", view: view(scale) });

beforeEach(() => {
  native.resourcesSample.mockReset();
  native.resourcesStop.mockReset();
  native.resourcesStop.mockResolvedValue(undefined);
});
afterEach(async () => {
  await cleanup();
});

const frames = (container: HTMLElement) =>
  [...container.querySelectorAll<HTMLElement>(".tile, .line")].map((node) => {
    const box = node.getBoundingClientRect();
    return [box.x, box.y, box.width, box.height];
  });

test("names and values show: totals, the fixed parts and a row per tab", async () => {
  native.resourcesSample.mockResolvedValue(ok(1));
  const screen = await render(ResourcesBody);
  await expect.poll(() => screen.container.textContent).toContain("Example docs");
  const text = screen.container.textContent ?? "";
  for (const expected of [
    m.resources_group_app(),
    m.resources_group_interface(),
    m.resources_group_gpu(),
    "Another page",
    "900 MB",
    "13 %",
  ])
    expect(text).toContain(expected);
  // The side panel keeps three columns; the page adds more.
  expect(screen.container.querySelectorAll(".head .number")).toHaveLength(2);
});

test("the next sample changes the text while every tile and row stays where it was", async () => {
  native.resourcesSample.mockResolvedValue(ok(1));
  const screen = await render(ResourcesBody, { wide: true });
  await expect.poll(() => screen.container.textContent).toContain("Example docs");
  const before = frames(screen.container);
  const text = screen.container.textContent;
  native.resourcesSample.mockResolvedValue(ok(7));
  await expect.poll(() => screen.container.textContent, { timeout: 4000 }).not.toBe(text);
  expect(frames(screen.container)).toEqual(before);
  expect(screen.container.querySelectorAll(".head .number")).toHaveLength(5);
});

test("closing stops the sampling and tells native", async () => {
  native.resourcesSample.mockResolvedValue(ok(1));
  const screen = await render(ResourcesBody);
  await expect.poll(() => screen.container.textContent).toContain("Example docs");
  await screen.unmount();
  expect(native.resourcesStop).toHaveBeenCalledOnce();
  const asked = native.resourcesSample.mock.calls.length;
  await new Promise((resolve) => setTimeout(resolve, 2300));
  expect(native.resourcesSample).toHaveBeenCalledTimes(asked);
});

test("a system that cannot measure says so at the same size", async () => {
  native.resourcesSample.mockResolvedValue({ status: "unsupported" });
  const screen = await render(ResourcesBody);
  await expect.poll(() => screen.container.textContent).toContain(m.resources_unsupported());
  expect(screen.container.querySelectorAll(".tile")).toHaveLength(4);
});
