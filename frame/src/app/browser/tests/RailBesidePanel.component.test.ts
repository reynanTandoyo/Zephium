import "$styles/global.css";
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

const native = vi.hoisted(() => ({
  split: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
  run: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
  settings: vi.fn(async () => ({ accepted: true, operation_id: null })),
  width: vi.fn(async (_width: number | null, _travel: boolean, _revision: number | null) => {}),
  hidden: vi.fn(async (_hidden: boolean) => {}),
}));

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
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
