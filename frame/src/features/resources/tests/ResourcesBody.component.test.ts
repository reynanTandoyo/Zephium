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
  [...container.querySelectorAll<HTMLElement>(".overview, .chart, .row, .local")].map((node) => {
    const box = node.getBoundingClientRect();
    return [box.x, box.y, box.width, box.height];
  });

test("headline, sections, sorted rows, interface help and footer show", async () => {
  native.resourcesSample.mockResolvedValue(ok(1));
  const screen = await render(ResourcesBody);
  await expect.poll(() => screen.container.textContent).toContain("Example docs");
  const text = screen.container.textContent ?? "";
  for (const expected of [
    "900 MB",
    m.resources_used_by_zephium(),
    "13 %",
    m.resources_section_zephium(),
    m.resources_section_tabs(),
    m.resources_group_app(),
    m.resources_group_interface(),
    m.resources_group_interface_help(),
    m.resources_group_gpu(),
    "Example docs",
    "Another page",
    m.resources_footer_local(),
  ])
    expect(text).toContain(expected);

  // Zephium rows are sorted by memory descending: Interface (200 MB) before App (100 MB) before Graphics (50 MB).
  const names = [...screen.container.querySelectorAll(".row .name")].map((n) => n.textContent);
  expect(names).toEqual([
    m.resources_group_interface(),
    m.resources_group_app(),
    m.resources_group_gpu(),
    "Example docs",
    "Another page",
  ]);
  // Every row has a share bar.
  expect(screen.container.querySelectorAll(".row .meter .fill")).toHaveLength(5);
});

test("the next sample changes the text while container geometry stays stable", async () => {
  native.resourcesSample.mockResolvedValue(ok(1));
  const screen = await render(ResourcesBody, { wide: true });
  await expect.poll(() => screen.container.textContent).toContain("Example docs");
  const before = frames(screen.container);
  const text = screen.container.textContent;
  native.resourcesSample.mockResolvedValue(ok(7));
  await expect.poll(() => screen.container.textContent, { timeout: 4000 }).not.toBe(text);
  expect(frames(screen.container)).toEqual(before);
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

test("a system that cannot measure says so with overview and chart kept in place", async () => {
  native.resourcesSample.mockResolvedValue({ status: "unsupported" });
  const screen = await render(ResourcesBody);
  await expect.poll(() => screen.container.textContent).toContain(m.resources_unsupported());
  expect(screen.container.querySelector(".overview")).not.toBeNull();
  expect(screen.container.querySelector(".chart")).not.toBeNull();
  expect(screen.container.querySelector(".local")).not.toBeNull();
});
