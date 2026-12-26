// Fork (T-1253): on Windows the toggle folds the column into the rail.
import { beforeEach, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  width: vi.fn(async (_width: number | null, _travel: boolean, _revision: number | null) => {}),
  hidden: vi.fn(async (_hidden: boolean) => {}),
  set: vi.fn(async (_key: string, _value: string) => ({ operation_id: null, accepted: true })),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    sidebarSetWidth: native.width,
    sidebarSetHidden: native.hidden,
    settingSet: native.set,
    settingGet: vi.fn(async (key: string) => (key === "sidebar.mode" ? "compact" : null)),
  });
});
vi.mock("$shared/platform", async (original) => ({
  ...(await original<typeof import("$shared/platform")>()),
  IS_WINDOWS: true,
}));

const {
  COMPACT_WIDTH,
  SNAP_THRESHOLD,
  adoptResizeWidth,
  effectiveWidth,
  expanded,
  init,
  isCompact,
  isHidden,
  setMode,
  sidebarMode,
  toggleMode,
} = await import("../sidebar-mode.svelte");

beforeEach(() => {
  setMode("default");
  vi.clearAllMocks();
});

it("the toggle folds the column into the rail and brings it back at its width", () => {
  const width = expanded();
  toggleMode();
  expect([sidebarMode(), isCompact(), isHidden()]).toEqual(["compact", true, false]);
  expect(effectiveWidth()).toBe(COMPACT_WIDTH);
  expect(native.width.mock.calls.at(-1)?.slice(0, 2)).toEqual([COMPACT_WIDTH, true]);
  expect(native.hidden).toHaveBeenLastCalledWith(false);
  expect(native.set).toHaveBeenCalledWith("sidebar.mode", "compact");
  toggleMode();
  expect([sidebarMode(), effectiveWidth()]).toEqual(["default", width]);
});

it("a drag past the threshold lands on the rail, and out of it on the full column", () => {
  adoptResizeWidth(SNAP_THRESHOLD - 30);
  expect(sidebarMode()).toBe("compact");
  expect(native.width.mock.calls.at(-1)?.[0]).toBe(COMPACT_WIDTH);
  // Released a little beside the rail, it goes back to the rail's own width.
  adoptResizeWidth(COMPACT_WIDTH + 20);
  expect(sidebarMode()).toBe("compact");
  expect(native.width.mock.calls.at(-1)?.[0]).toBe(COMPACT_WIDTH);
  adoptResizeWidth(SNAP_THRESHOLD + 80);
  expect(sidebarMode()).toBe("default");
});

it("a rail that was stored is a rail again at the next start", async () => {
  vi.stubGlobal("window", new EventTarget());
  await init();
  vi.unstubAllGlobals();
  expect(sidebarMode()).toBe("compact");
});

it("hidden stays a shape of its own, and the toggle brings the column back from it", () => {
  setMode("hidden");
  expect(isHidden()).toBe(true);
  toggleMode();
  expect(sidebarMode()).toBe("default");
});
