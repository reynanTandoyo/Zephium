import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { ItemsChanged, MediaCaptureView, SidebarNodeView } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import * as sidebar from "$session/sidebar-mode.svelte";
import * as tools from "$session/tools.svelte";
import Shell from "../Shell.svelte";
import { settle } from "./look-bench";
import { preloadWorkStage } from "./work-stage";

const native = vi.hoisted(() => ({
  activate: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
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
    tabsActivate: native.activate,
    runCommand: async () => ({ accepted: true, operation_id: null }),
    settingGet: async () => null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
    sidebarSetHidden: async () => {},
    sidebarSetWidth: async () => {},
    sidebarPeek: async () => {},
    sidebarResize: async () => false,
    sidebarResizeGuide: async () => true,
    mailAccounts: async () => ({ status: "ok", data: [] }),
    calendarAccounts: async () => ({ status: "ok", data: [] }),
    calendarCalendars: async () => ({ status: "ok", data: [] }),
    calendarEvents: async () => ({ status: "ok", data: { occurrences: [], truncated: false } }),
  });
});

const call = (over: Partial<MediaCaptureView> = {}): MediaCaptureView => ({
  navigation_id: "n1",
  camera: "none",
  microphone: "active",
  ...over,
});

let projection = 100;
function project(
  titles: Record<string, string> = {},
  capture: Record<string, MediaCaptureView> = {},
) {
  const all = ["a", "b"].map((id) =>
    tabFixture({
      id,
      title: titles[id] ?? `Tab ${id}`,
      capture: capture[id] ?? null,
      projection_revision: revision(projection + 1),
    }),
  );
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
  };
  emitNativeEvent("itemsChanged", items);
}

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
  await cleanup();
  tools.close();
  emitNativeEvent("uiCommand", "browser.return");
  sidebar.holdShown(false);
  sidebar.setMode("default");
  document.documentElement.removeAttribute("data-theme");
  await applyLanguage("en");
  surface.dispose();
  tabs.dispose();
  uiCommands.dispose();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

const rect = (element: Element | null) => {
  const { left, top, width, height } = element!.getBoundingClientRect();
  return [left, top, width, height].map((value) => Math.round(value * 100) / 100);
};

// Everything the call must not move: the rail's column, its list and its dock.
function frame(root: HTMLElement) {
  return [
    ".sidebar-browser-column",
    ".sidebar-mode-body",
    ".dock[data-compact='true']",
    "[data-call-layer]",
  ].map((selector) => rect(root.querySelector(selector)));
}

async function inMail() {
  const screen = await render(Shell);
  emitNativeEvent("uiCommand", "browser.mail");
  await vi.waitFor(() => {
    expect(screen.container.querySelector(".dock[data-compact='true']")).not.toBeNull();
    expect(screen.container.querySelector("[data-call-layer]")).not.toBeNull();
  });
  // The column's body settles in over 200 ms when the mode changes.
  await settle();
  return screen;
}

test("a call in another tab shows a return button over the rail in Mail without moving anything", async () => {
  const screen = await inMail();
  const root = screen.container;
  const before = frame(root);
  expect(root.querySelector("[data-call-layer] button")).toBeNull();
  expect(before[3]?.[3]).toBe(0);

  project({}, { b: call() });
  await vi.waitFor(() => expect(root.querySelector("[data-call-layer] button")).not.toBeNull());
  const during = frame(root);
  expect(during).toEqual(before);
  const button = root.querySelector<HTMLElement>("[data-call-layer] button")!;
  expect(button.getAttribute("aria-label")).toBe("Return to the call in Tab b");
  const size = rect(button);
  expect(size[2]).toBe(36);
  expect(size[3]).toBe(36);
  // The button sits over the rail, inside the column, above the dock.
  const dock = root.querySelector(".dock[data-compact='true']")!.getBoundingClientRect();
  expect(button.getBoundingClientRect().bottom).toBeLessThanOrEqual(dock.top);
  expect(button.getBoundingClientRect().left).toBeGreaterThanOrEqual(
    root.querySelector(".sidebar-browser-column")!.getBoundingClientRect().left,
  );

  project();
  await vi.waitFor(() => expect(root.querySelector("[data-call-layer] button")).toBeNull());
  expect(frame(root)).toEqual(before);
});

test("the button returns to the calling tab with a click or the keyboard", async () => {
  const screen = await inMail();
  project({}, { b: call({ camera: "active" }) });
  const button = page.getByRole("button", { name: "Return to the call in Tab b" });
  await expect.element(button).toBeVisible();

  await button.click();
  expect(native.activate).toHaveBeenLastCalledWith("b");

  native.activate.mockClear();
  (screen.container.querySelector("[data-call-layer] button") as HTMLElement).focus();
  await userEvent.keyboard("{Enter}");
  expect(native.activate).toHaveBeenCalledWith("b");
  native.activate.mockClear();
  await userEvent.keyboard(" ");
  expect(native.activate).toHaveBeenCalledWith("b");
});

test("it stays in Calendar and Work and is absent from Browse", async () => {
  project({}, { b: call() });
  const screen = await render(Shell);
  const root = screen.container;
  // Browse: the tile and rows already carry the call.
  expect(root.querySelector("[data-call-layer]")).toBeNull();

  for (const [command, name] of [
    ["browser.calendar", "calendar"],
    ["browser.work", "work"],
  ] as const) {
    emitNativeEvent("uiCommand", command);
    await vi.waitFor(() => expect(root.querySelector(`[data-page='${name}']`)).not.toBeNull());
    await vi.waitFor(() => expect(root.querySelector("[data-call-layer] button")).not.toBeNull());
  }
  emitNativeEvent("uiCommand", "browser.return");
  await vi.waitFor(() => expect(root.querySelector("[data-call-layer]")).toBeNull());
});

test("long German and Russian labels leave the button and the rail as they were", async () => {
  const screen = await inMail();
  const root = screen.container;
  const title = "Quartalsbesprechung der Entwicklungsabteilung mit allen Beteiligten und Gästen";
  project({ b: title }, { b: call() });
  await vi.waitFor(() => expect(root.querySelector("[data-call-layer] button")).not.toBeNull());
  const base = frame(root);
  const baseButton = rect(root.querySelector("[data-call-layer] button"));

  const russian = "Квартальное совещание отдела разработки со всеми участниками и гостями";
  for (const [locale, name, expected] of [
    ["de", title, `Zurück zum Anruf in ${title}`],
    ["ru", russian, `Вернуться к звонку в ${russian}`],
  ] as const) {
    await applyLanguage(locale);
    project({ b: name }, { b: call() });
    await vi.waitFor(() =>
      expect(root.querySelector("[data-call-layer] button")?.getAttribute("aria-label")).toBe(
        expected,
      ),
    );
    expect(frame(root), locale).toEqual(base);
    expect(rect(root.querySelector("[data-call-layer] button")), locale).toEqual(baseButton);
  }
});

test("it is visible against the rail in light and dark themes", async () => {
  const screen = await inMail();
  const root = screen.container;
  project({}, { b: call() });
  await vi.waitFor(() => expect(root.querySelector("[data-call-layer] button")).not.toBeNull());
  const button = root.querySelector<HTMLElement>("[data-call-layer] button")!;
  const before = frame(root);

  const colours = new Set<string>();
  for (const theme of [null, "dark"]) {
    if (theme) document.documentElement.setAttribute("data-theme", theme);
    else document.documentElement.removeAttribute("data-theme");
    await vi.waitFor(() => {
      const style = getComputedStyle(button);
      expect(style.backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
      expect(style.backgroundColor).not.toBe(getComputedStyle(document.body).backgroundColor);
    });
    colours.add(getComputedStyle(button).backgroundColor);
    expect(frame(root)).toEqual(before);
  }
  expect(colours.size).toBeGreaterThan(0);
});
