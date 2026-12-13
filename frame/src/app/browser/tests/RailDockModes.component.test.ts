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

let projection = 100;
function project(overrides: Partial<ItemsChanged> = {}) {
  const all = ["a", "b"].map((id) => tabFixture({ id, title: `Tab ${id}` }));
  const items: ItemsChanged = {
    projection_revision: revision(++projection),
    profile: { id: "profile", name: "Personal", kind: "default" },
    spaces: [spaceFixture("home", "Home")],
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
  emitNativeEvent("uiCommand", "browser.return");
  sidebar.setMode("default");
  project();
});

afterEach(async () => {
  await cleanup();
  tools.close();
  emitNativeEvent("uiCommand", "browser.return");
  sidebar.holdShown(false);
  sidebar.setMode("default");
  surface.dispose();
  tabs.dispose();
  uiCommands.dispose();
  vi.clearAllMocks();
});

test("rail keeps profile/settings shelf in Mail, Calendar and Work without moving the dock", async () => {
  const screen = await render(Shell);

  // Switch to Mail mode
  emitNativeEvent("uiCommand", "browser.mail");
  await vi.waitFor(() => {
    expect(
      screen.container.querySelector(".dock[data-compact='true'] [data-morph='profile']"),
    ).not.toBeNull();
  });

  const mailDock = screen.container.querySelector<HTMLElement>(".dock[data-compact='true']")!;
  const mailProfile = mailDock.querySelector<HTMLElement>("[data-morph='profile']")!;
  const mailDockRect = mailDock.getBoundingClientRect();
  const mailProfileRect = mailProfile.getBoundingClientRect();
  expect(mailProfileRect.height).toBeGreaterThan(0);
  expect(mailProfileRect.width).toBeGreaterThan(0);

  // Switch to Calendar mode: profile shelf stays visible and dock does not jump
  emitNativeEvent("uiCommand", "browser.calendar");
  await vi.waitFor(() => {
    expect(screen.container.querySelector("[data-page='calendar']")).not.toBeNull();
  });

  const calDock = screen.container.querySelector<HTMLElement>(".dock[data-compact='true']")!;
  const calProfile = calDock.querySelector<HTMLElement>("[data-morph='profile']")!;
  expect(calProfile).not.toBeNull();
  const calDockRect = calDock.getBoundingClientRect();
  const calProfileRect = calProfile.getBoundingClientRect();
  expect(calDockRect.top).toBeCloseTo(mailDockRect.top, 0);
  expect(calDockRect.left).toBeCloseTo(mailDockRect.left, 0);
  expect(calDockRect.width).toBeCloseTo(mailDockRect.width, 0);
  expect(calDockRect.height).toBeCloseTo(mailDockRect.height, 0);
  expect(calProfileRect.top).toBeCloseTo(mailProfileRect.top, 0);
  expect(calProfileRect.left).toBeCloseTo(mailProfileRect.left, 0);

  // Switch to Work mode: the profile closes the rail there too (T-807), in the same place.
  emitNativeEvent("uiCommand", "browser.work");
  await vi.waitFor(() => {
    expect(screen.container.querySelector("[data-page='work']")).not.toBeNull();
  });
  const workProfile = screen.container.querySelector<HTMLElement>(
    ".dock[data-compact='true'] [data-morph='profile']",
  );
  expect(workProfile).not.toBeNull();
  const workProfileRect = workProfile!.getBoundingClientRect();
  expect(workProfileRect.height).toBeGreaterThan(0);
  expect(workProfileRect.left).toBeCloseTo(mailProfileRect.left, 0);
});
