import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import type { ItemsChanged, SidebarNodeView } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { remembered } from "$domain/remembered";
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
    mailAccounts: async () => ({ status: "ok", data: [] }),
    calendarAccounts: async () => ({ status: "ok", data: [] }),
    calendarCalendars: async () => ({ status: "ok", data: [] }),
    calendarEvents: async () => ({ status: "ok", data: { occurrences: [], truncated: false } }),
  });
});

const DOCK_FOLD_KEY = "zephium.rail.dock-fold.v1";
const stored = () => remembered.get(DOCK_FOLD_KEY);

let projection = 100;
function project() {
  const all = ["a", "b", "e"].map((id) => tabFixture({ id, title: `Tab ${id}` }));
  const items: ItemsChanged = {
    projection_revision: revision(++projection),
    profile: { id: "profile", name: "Personal", kind: "default" },
    spaces: [spaceFixture("home", "Home")],
    active_space_id: "home",
    nodes: all.map((tab) => ({
      id: tab.id,
      parent_id: null,
      section: tab.id === "e" ? "favorites" : "today",
      kind: { type: "tab", tab_id: tab.id },
    })) as SidebarNodeView[],
    tabs: all,
    active: "a",
    split_group: null,
  };
  emitNativeEvent("itemsChanged", items);
}

const box = (element: Element) => {
  const { top, left, width, height } = element.getBoundingClientRect();
  return { top, left, width, height };
};
const visible = (element: Element | null) => {
  if (!element) return false;
  const { width, height } = element.getBoundingClientRect();
  return width > 0 && height > 0;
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
  // The store lives as long as the module, so a folded test unfolds it again
  // through the toggle, which is also what keeps the next test's start shown.
  if (stored() === "folded") {
    await cleanup();
    const screen = await render(Shell);
    emitNativeEvent("uiCommand", "browser.mail");
    await vi.waitFor(() => expect(screen.container.querySelector(".dock-fold")).not.toBeNull());
    await screen.getByRole("button", { name: "Show extensions and Essentials" }).click();
  }
  await cleanup();
  tools.close();
  emitNativeEvent("uiCommand", "browser.return");
  sidebar.holdShown(false);
  sidebar.setMode("default");
  surface.dispose();
  tabs.dispose();
  uiCommands.dispose();
  remembered.remove(DOCK_FOLD_KEY);
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

const essentials = (root: ParentNode) =>
  root.querySelector<HTMLElement>(
    ".dock[data-compact='true'] .rail-sites [data-zephium-tab-id='e']",
  );

test("the toggle sits above the profile, folds the Essentials in place and the choice is kept", async () => {
  const screen = await render(Shell);
  emitNativeEvent("uiCommand", "browser.mail");
  await vi.waitFor(() => {
    expect(screen.container.querySelector(".dock[data-compact='true'] .dock-fold")).not.toBeNull();
    expect(visible(essentials(screen.container))).toBe(true);
  });
  const dock = screen.container.querySelector<HTMLElement>(".dock[data-compact='true']")!;
  const fold = dock.querySelector<HTMLElement>(".dock-fold")!;
  const profile = dock.querySelector<HTMLElement>("[data-morph='profile']")!;
  const site = essentials(screen.container)!;
  expect(dock.querySelector(".dock-rule")).toBeNull();
  expect(site.getBoundingClientRect().bottom).toBeLessThanOrEqual(fold.getBoundingClientRect().top);
  expect(fold.getBoundingClientRect().bottom).toBeLessThanOrEqual(
    profile.getBoundingClientRect().top,
  );
  expect(fold.getAttribute("aria-expanded")).toBe("true");
  const profileBox = box(profile);
  const foldBox = box(fold);

  await screen.getByRole("button", { name: "Hide extensions and Essentials" }).click();
  await vi.waitFor(() => expect(visible(essentials(screen.container))).toBe(false));
  expect(box(profile)).toEqual(profileBox);
  expect(box(fold)).toEqual(foldBox);
  expect(fold.getAttribute("aria-expanded")).toBe("false");
  expect(stored()).toBe("folded");

  // The choice follows the mode.
  emitNativeEvent("uiCommand", "browser.calendar");
  await vi.waitFor(() =>
    expect(screen.container.querySelector("[data-page='calendar']")).not.toBeNull(),
  );
  expect(visible(essentials(screen.container))).toBe(false);
  emitNativeEvent("uiCommand", "browser.work");
  await vi.waitFor(() =>
    expect(screen.container.querySelector("[data-page='work']")).not.toBeNull(),
  );
  expect(visible(essentials(screen.container))).toBe(false);
  expect(
    box(
      screen.container.querySelector<HTMLElement>(
        ".dock[data-compact='true'] [data-morph='profile']",
      )!,
    ),
  ).toEqual(profileBox);

  await screen.getByRole("button", { name: "Show extensions and Essentials" }).click();
  await vi.waitFor(() => expect(visible(essentials(screen.container))).toBe(true));
  expect(stored()).toBe("shown");
});

test("a window that starts with the fold stored starts folded", async () => {
  const first = await render(Shell);
  emitNativeEvent("uiCommand", "browser.mail");
  await vi.waitFor(() => expect(first.container.querySelector(".dock-fold")).not.toBeNull());
  await first.getByRole("button", { name: "Hide extensions and Essentials" }).click();
  expect(stored()).toBe("folded");
  await cleanup();
  const again = await render(Shell);
  emitNativeEvent("uiCommand", "browser.mail");
  await vi.waitFor(() => expect(again.container.querySelector(".dock-fold")).not.toBeNull());
  expect(visible(essentials(again.container))).toBe(false);
  expect(again.container.querySelector(".dock[data-folded]")).not.toBeNull();
});

test("Browse keeps its rule and has no toggle", async () => {
  sidebar.setMode("compact");
  const screen = await render(Shell);
  await vi.waitFor(() =>
    expect(screen.container.querySelector(".dock[data-compact='true']")).not.toBeNull(),
  );
  expect(screen.container.querySelector(".dock-fold")).toBeNull();
  expect(screen.container.querySelector(".dock[data-compact='true'] .dock-rule")).not.toBeNull();
  expect(visible(essentials(screen.container))).toBe(true);
});
