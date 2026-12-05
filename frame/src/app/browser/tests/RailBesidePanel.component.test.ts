import "$styles/global.css";
import "$styles/browser.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import type { ItemsChanged, SidebarNodeView } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import * as sidebar from "$session/sidebar-mode.svelte";
import * as tools from "$session/tools.svelte";
import Shell from "../Shell.svelte";
import { preloadWorkStage } from "./work-stage";

const native = vi.hoisted(() => ({
  split: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
  run: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
  settings: vi.fn(async () => ({ accepted: true, operation_id: null })),
  width: vi.fn(async (_width: number | null, _travel: boolean, _revision: number | null) => {}),
  hidden: vi.fn(async (_hidden: boolean) => {}),
}));

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
await preloadWorkStage();
vi.mock("$features/tools", () => ({ loadToolSlot: () => import("./SplitToolStub.svelte") }));
vi.mock("$features/notes", () => ({ loadNotesPage: () => import("./StageStub.svelte") }));
vi.mock("$shared/lib/motion", async (original) => ({
  ...(await original<typeof import("$shared/lib/motion")>()),
  reducedMotion: () => true,
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pagePermissionCardHost: async () => {},
    tabsBootstrap: async () => {},
    tabsSplit: native.split,
    runCommand: native.run,
    settingGet: async () => null,
    settingSet: native.settings,
    sidebarSetHidden: native.hidden,
    sidebarSetWidth: native.width,
    sidebarPeek: async () => {},
    sidebarResize: async () => false,
    sidebarResizeGuide: async () => true,
  });
});

let projection = 100;
function project(overrides: Partial<ItemsChanged> = {}) {
  const all = ["a", "b"].map((id) => tabFixture({ id, title: `Tab ${id}` }));
  const items: ItemsChanged = {
    projection_revision: revision(++projection),
    profile: { id: "profile", name: "Personal", kind: "default" },
    spaces: [spaceFixture("home", "Home"), spaceFixture("other", "Other")],
    active_space_id: "home",
    nodes: all.map((tab) => ({
      id: tab.id,
      parent_id: null,
      section: "today",
      kind: { type: "tab", tab_id: tab.id },
    })) as SidebarNodeView[],
    tabs: all,
    active: "a",
    split_group: null,
    ...overrides,
  };
  emitNativeEvent("itemsChanged", items);
  return items;
}

// The Shell warms its heavy pages when the window is idle. A request that is
// still in flight for a mocked module when the test file ends is aborted by the
// browser and ends the run with "route.fulfill: Route is already handled" (T-519).
beforeEach(() => {
  vi.stubGlobal("requestIdleCallback", () => 0);
  vi.stubGlobal("cancelIdleCallback", () => {});
});
afterEach(() => {
  vi.unstubAllGlobals();
});

beforeEach(async () => {
  await page.viewport(900, 700);
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  await surface.init();
  await tabs.init();
  await uiCommands.init();
  emitNativeEvent("uiCommand", "test.reset");
  sidebar.setMode("default");
  project();
});

afterEach(async () => {
  delete document.documentElement.dataset.density;
  await cleanup();
  tools.close();
  sidebar.holdShown(false);
  sidebar.setMode("default");
  surface.dispose();
  tabs.dispose();
  uiCommands.dispose();
  vi.clearAllMocks();
});

test("beside the Notes panel the rail's four modes stand whole, in order, above search", async () => {
  tools.open("notes");
  const screen = await render(Shell);
  const rail = screen.container.querySelector<HTMLElement>(".sidebar-tool-rail")!;
  const header = screen.container.querySelector<HTMLElement>("header")!;
  const names = ["Browse", "Work", "Mail", "Calendar"];
  const buttons = names.map((name) => screen.getByRole("button", { name, exact: true }));
  for (const button of buttons) await expect.element(button).toBeVisible();
  const search = screen.getByRole("button", { name: "Search or enter an address", exact: true });
  await expect.element(search).toBeVisible();

  const railRect = rail.getBoundingClientRect();
  const headRect = header.getBoundingClientRect();
  const rects = buttons.map((button) => button.element().getBoundingClientRect());
  for (const rect of rects) {
    // Whole, inside the rail's column, and below the window's top row.
    expect(rect.height).toBeGreaterThan(0);
    expect(rect.top).toBeGreaterThanOrEqual(headRect.bottom);
    expect(rect.left).toBeGreaterThanOrEqual(railRect.left);
    expect(rect.right).toBeLessThanOrEqual(railRect.right);
    expect(rect.bottom).toBeLessThanOrEqual(railRect.bottom);
  }
  // In order, none over another.
  for (let at = 1; at < rects.length; at++) {
    expect(rects[at]!.top).toBeGreaterThanOrEqual(rects[at - 1]!.bottom - 0.5);
  }
  // Search stands under the last mode, not on it.
  expect(search.element().getBoundingClientRect().top).toBeGreaterThanOrEqual(rects[3]!.bottom);
  // The thumb sits on the active mode (Browse).
  const thumb = screen.container
    .querySelector<HTMLElement>(".mode-switch .thumb")!
    .getBoundingClientRect();
  expect(thumb.top).toBeCloseTo(rects[0]!.top, 0);
  expect(thumb.left).toBeCloseTo(rects[0]!.left, 0);
  expect(thumb.height).toBeCloseTo(rects[0]!.height, 0);
  // Each mode draws its own mark.
  const marks = buttons.map((button) => button.element().querySelector("svg")?.innerHTML ?? "");
  expect(marks.every((mark) => mark.length > 0)).toBe(true);
  expect(new Set(marks).size).toBe(4);
  // The switch is there once, not also in the header row.
  expect(header.querySelector(".mode-switch")).toBeNull();
  expect(screen.container.querySelectorAll(".mode-switch")).toHaveLength(1);
});

test("rail mode pill and search tile match rail tab tiles, fit centred in 56px, and stay still on mode switch", async () => {
  tools.open("notes");
  const screen = await render(Shell);
  const rail = screen.container.querySelector<HTMLElement>(".sidebar-tool-rail")!;
  const pill = screen.container.querySelector<HTMLElement>(".mode-switch")!;
  const modes = [...screen.container.querySelectorAll<HTMLElement>(".mode-switch .mode")];
  const search = screen.container.querySelector<HTMLElement>(".rail-search .icon-button")!;
  const railTab = screen.container.querySelector<HTMLElement>(".rail-item")!;

  expect(rail.getBoundingClientRect().width).toBeCloseTo(56, 0);

  const tabRect = railTab.getBoundingClientRect();
  const searchRect = search.getBoundingClientRect();
  expect(searchRect.width).toBeCloseTo(tabRect.width, 0);
  expect(searchRect.height).toBeCloseTo(tabRect.height, 0);
  expect(getComputedStyle(search).borderRadius).toBe(getComputedStyle(railTab).borderRadius);

  const searchMark = search.querySelector("svg")!.getBoundingClientRect();
  expect(searchMark.width).toBeCloseTo(16, 0);
  expect(searchMark.height).toBeCloseTo(16, 0);

  // Mode pill (cell + padding) and search tile fit and are centred in the 56px rail.
  const railRect = rail.getBoundingClientRect();
  const pillRect = pill.getBoundingClientRect();
  expect(pillRect.width).toBeLessThanOrEqual(railRect.width);
  expect(pillRect.left - railRect.left).toBeCloseTo(railRect.right - pillRect.right, 0);
  expect(searchRect.left - railRect.left).toBeCloseTo(railRect.right - searchRect.right, 0);

  // Compact density in browser.css sets --row-sidebar to 32px inside .browser-sidebar.
  document.documentElement.dataset.density = "compact";
  for (const mode of modes) {
    const box = mode.getBoundingClientRect();
    expect(box.width).toBeCloseTo(32, 0);
    expect(box.height).toBeCloseTo(32, 0);
  }
  const compactSearch = search.getBoundingClientRect();
  expect(compactSearch.width).toBeCloseTo(32, 0);
  expect(compactSearch.height).toBeCloseTo(32, 0);
});

test("in the compact rail, switching modes keeps the rail column and mode cells still", async () => {
  sidebar.setMode("compact");
  const screen = await render(Shell);
  const pill = screen.container.querySelector<HTMLElement>(".mode-switch")!;
  const modes = [...screen.container.querySelectorAll<HTMLElement>(".mode-switch .mode")];
  expect(modes).toHaveLength(4);

  const snapshot = () => [
    pill.getBoundingClientRect(),
    ...modes.map((m) => m.getBoundingClientRect()),
  ];
  const before = snapshot();
  emitNativeEvent("uiCommand", "browser.work");
  await expect
    .element(screen.getByRole("button", { name: "Work", exact: true }))
    .toHaveAttribute("aria-pressed", "true");
  const afterWork = snapshot();
  for (let i = 0; i < before.length; i++) {
    expect(afterWork[i]!.top).toBeCloseTo(before[i]!.top, 0);
    expect(afterWork[i]!.left).toBeCloseTo(before[i]!.left, 0);
    expect(afterWork[i]!.width).toBeCloseTo(before[i]!.width, 0);
    expect(afterWork[i]!.height).toBeCloseTo(before[i]!.height, 0);
  }

  emitNativeEvent("uiCommand", "browser.return");
  await expect
    .element(screen.getByRole("button", { name: "Browse", exact: true }))
    .toHaveAttribute("aria-pressed", "true");
  const afterBrowse = snapshot();
  for (let i = 0; i < before.length; i++) {
    expect(afterBrowse[i]!.top).toBeCloseTo(before[i]!.top, 0);
    expect(afterBrowse[i]!.left).toBeCloseTo(before[i]!.left, 0);
  }
  await new Promise((resolve) => setTimeout(resolve, 50));
});

test("switching to Work while a tool panel is open keeps one mode switch without a 162px rail jump", async () => {
  tools.open("notes");
  const screen = await render(Shell);
  const firstTab = screen.container.querySelector<HTMLElement>(".rail-item")!;
  const beforeTabTop = firstTab.getBoundingClientRect().top;
  expect(screen.container.querySelectorAll(".mode-switch")).toHaveLength(1);

  emitNativeEvent("uiCommand", "browser.work");
  await expect
    .element(screen.getByRole("button", { name: "Work", exact: true }))
    .toHaveAttribute("aria-pressed", "true");

  // Never duplicates the mode switch (once in compact header, once in body),
  // eliminating the 162px jump when switching to Work while a tool panel is open.
  expect(screen.container.querySelectorAll(".mode-switch")).toHaveLength(1);
  const afterTabTop = screen.container
    .querySelector<HTMLElement>(".rail-item")!
    .getBoundingClientRect().top;
  expect(Math.abs(afterTabTop - beforeTabTop)).toBeLessThan(80);
});
