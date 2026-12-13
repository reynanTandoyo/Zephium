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
import { preloadWorkStage } from "./work-stage";

const native = vi.hoisted(() => ({
  run: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
  settings: vi.fn(async () => ({ accepted: true, operation_id: null })),
  width: vi.fn(async (_width: number | null, _travel: boolean, _revision: number | null) => {}),
  hidden: vi.fn(async (_hidden: boolean) => {}),
  switchSpace: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
}));

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
await preloadWorkStage();
vi.mock("$features/tools", () => ({ loadToolSlot: () => import("./SplitToolStub.svelte") }));
vi.mock("$shared/lib/motion", async (original) => ({
  ...(await original<typeof import("$shared/lib/motion")>()),
  reducedMotion: () => true,
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pagePermissionCardHost: async () => {},
    tabsBootstrap: async () => {},
    runCommand: native.run,
    settingGet: async () => null,
    settingSet: native.settings,
    sidebarSetHidden: native.hidden,
    sidebarSetWidth: native.width,
    sidebarPeek: async () => {},
    sidebarResize: async () => false,
    sidebarResizeGuide: async () => true,
    spacesSwitch: native.switchSpace,
    mailAccounts: async () => ({ status: "ok", data: [] }),
    calendarAccounts: async () => ({ status: "ok", data: [] }),
    calendarCalendars: async () => ({ status: "ok", data: [] }),
    calendarEvents: async () => ({ status: "ok", data: { occurrences: [], truncated: false } }),
  });
});

let projection = 100;
function project(space = "home", ids = ["a", "b"]) {
  const all = ids.map((id) => tabFixture({ id, title: `Tab ${id}` }));
  const items: ItemsChanged = {
    projection_revision: revision(++projection),
    profile: { id: "profile", name: "Personal", kind: "default" },
    spaces: [spaceFixture("home", "Home"), spaceFixture("studio", "Studio")],
    active_space_id: space,
    nodes: all.map((tab) => ({
      id: tab.id,
      parent_id: null,
      section: "today",
      kind: { type: "tab", tab_id: tab.id },
    })) as SidebarNodeView[],
    tabs: all,
    active: ids[0]!,
    split_group: null,
  };
  emitNativeEvent("itemsChanged", items);
}

// The store is private to the tabs feature and lives as long as the module, so
// the tests fold it through the menu and unfold it the same way.
const RAIL_TABS_FOLD_KEY = "zephium.rail.tabs-fold.v1";
const folded = () => globalThis.localStorage.getItem(RAIL_TABS_FOLD_KEY) === "folded";

const railIds = (root: ParentNode) =>
  [...root.querySelectorAll<HTMLElement>(".rail-list [data-zephium-tab-id]")].map(
    (row) => row.dataset.zephiumTabId,
  );
const box = (element: Element) => {
  const { top, left, width, height } = element.getBoundingClientRect();
  return { top, left, width, height };
};

// The Shell warms its heavy pages when the window is idle (T-519).
beforeEach(() => {
  vi.stubGlobal("requestIdleCallback", () => 0);
  vi.stubGlobal("cancelIdleCallback", () => {});
});

beforeEach(async () => {
  await page.viewport(900, 700);
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  await surface.init();
  await tabs.init();
  await uiCommands.init();
  emitNativeEvent("uiCommand", "browser.return");
  sidebar.setMode("default");
  project();
});

afterEach(async () => {
  if (folded()) {
    await cleanup();
    const screen = await render(Shell);
    emitNativeEvent("uiCommand", "browser.mail");
    await vi.waitFor(() => expect(screen.container.querySelector(".rail-spaces")).not.toBeNull());
    await screen.getByRole("button", { name: /^Spaces/ }).click();
    await screen.getByRole("menuitem", { name: "Show tabs" }).click();
  }
  await cleanup();
  tools.close();
  emitNativeEvent("uiCommand", "browser.return");
  sidebar.holdShown(false);
  sidebar.setMode("default");
  surface.dispose();
  tabs.dispose();
  uiCommands.dispose();
  globalThis.localStorage.removeItem(RAIL_TABS_FOLD_KEY);
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

test.each([
  ["browser.mail", "mail"],
  ["browser.calendar", "calendar"],
  ["browser.work", "work"],
])(
  "%s: the rail has the space button, switching keeps the mode and Hide tabs folds the tabs",
  async (command) => {
    const screen = await render(Shell);
    emitNativeEvent("uiCommand", command);
    await vi.waitFor(() => {
      expect(
        screen.container.querySelector(".dock[data-compact='true'] [data-morph='profile']"),
      ).not.toBeNull();
      expect(screen.container.querySelector(".rail-spaces")).not.toBeNull();
    });
    const mode = surface.currentPage();
    expect(mode).toBeTruthy();
    expect(railIds(screen.container)).toEqual(["a", "b"]);

    // Choosing another space switches the tab icons without leaving the mode.
    await screen.getByRole("button", { name: "Spaces — Home" }).click();
    await screen.getByRole("menuitem", { name: "Studio" }).click();
    expect(native.switchSpace).toHaveBeenCalledWith("studio");
    project("studio", ["c", "d"]);
    await vi.waitFor(() => expect(railIds(screen.container)).toEqual(["c", "d"]));
    expect(surface.currentPage()).toBe(mode);

    // Hide tabs folds the icons in place; the dock does not move.
    const dock = screen.container.querySelector<HTMLElement>(".dock[data-compact='true']")!;
    const dockBox = box(dock);
    const stage = screen.container.querySelector<HTMLElement>(".rail-stage")!;
    await screen.getByRole("button", { name: "Spaces — Studio" }).click();
    await screen.getByRole("menuitem", { name: "Hide tabs" }).click();
    expect(getComputedStyle(stage).visibility).toBe("hidden");
    expect(box(dock)).toEqual(dockBox);
    expect(globalThis.localStorage.getItem(RAIL_TABS_FOLD_KEY)).toBe("folded");
  },
);

test("the fold is kept when the mode changes", async () => {
  const screen = await render(Shell);
  emitNativeEvent("uiCommand", "browser.mail");
  await vi.waitFor(() => expect(screen.container.querySelector(".rail-spaces")).not.toBeNull());
  await screen.getByRole("button", { name: "Spaces — Home" }).click();
  await screen.getByRole("menuitem", { name: "Hide tabs" }).click();
  emitNativeEvent("uiCommand", "browser.calendar");
  await vi.waitFor(() =>
    expect(screen.container.querySelector("[data-page='calendar']")).not.toBeNull(),
  );
  await vi.waitFor(() => {
    const stage = screen.container.querySelector<HTMLElement>(".rail-stage");
    expect(stage).not.toBeNull();
    expect(getComputedStyle(stage!).visibility).toBe("hidden");
  });
});

test("Browse keeps its compact rail as it was: spaces, no fold, tabs shown", async () => {
  const screen = await render(Shell);
  // Fold the tabs in Mail, then come back to Browse with the rail compact.
  emitNativeEvent("uiCommand", "browser.mail");
  await vi.waitFor(() => expect(screen.container.querySelector(".rail-spaces")).not.toBeNull());
  await screen.getByRole("button", { name: "Spaces — Home" }).click();
  await screen.getByRole("menuitem", { name: "Hide tabs" }).click();
  expect(folded()).toBe(true);
  emitNativeEvent("uiCommand", "browser.return");
  sidebar.setMode("compact");
  await vi.waitFor(() => {
    expect(screen.container.querySelector("[data-page='mail']")).toBeNull();
    expect(screen.container.querySelector(".rail-spaces")).not.toBeNull();
  });
  await screen.getByRole("button", { name: "Spaces — Home" }).click();
  await expect.element(screen.getByRole("menuitem", { name: "Studio" })).toBeVisible();
  expect(screen.getByRole("menuitem", { name: "Hide tabs" }).query()).toBeNull();
  expect(screen.getByRole("menuitem", { name: "Show tabs" }).query()).toBeNull();
  const stage = screen.container.querySelector<HTMLElement>(".rail-stage")!;
  expect(getComputedStyle(stage).visibility).toBe("visible");
});
