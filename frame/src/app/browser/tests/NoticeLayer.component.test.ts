import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import type { ItemsChanged, PageRequestView, SidebarNodeView } from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import * as sidebar from "$session/sidebar-mode.svelte";
import * as tools from "$session/tools.svelte";
import { notice } from "./notice-state.svelte";
import Shell from "../Shell.svelte";

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
vi.mock("$features/tools", () => ({ loadToolSlot: () => import("./SplitToolStub.svelte") }));
vi.mock("$features/notes", () => ({ loadNotesPage: () => import("./StageStub.svelte") }));
vi.mock("$shared/lib/motion", async (original) => ({
  ...(await original<typeof import("$shared/lib/motion")>()),
  reducedMotion: () => true,
}));
vi.mock("$domain/blocker", async (original) => {
  const real = await original<typeof import("$domain/blocker")>();
  const { notice } = await import("./notice-state.svelte");
  return {
    ...real,
    hiding: {
      ...real.hiding,
      isActive: () => notice.hiding,
      added: () => [],
      isSaving: () => false,
      finish: () => {},
    },
  };
});
vi.mock("$domain/permissions", async (original) => {
  const real = await original<typeof import("$domain/permissions")>();
  const { notice } = await import("./notice-state.svelte");
  return {
    ...real,
    pagePermissions: {
      ...real.pagePermissions,
      prompt: () => notice.prompt,
      busy: () => false,
      failure: () => null,
      respond: () => {},
      hostInSidebar: () => () => {},
    },
  };
});
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pagePermissionCardHost: async () => {},
    tabsBootstrap: async () => {},
    runCommand: async () => ({ accepted: true, operation_id: null }),
    settingGet: async () => null,
    sidebarSetHidden: async () => {},
    sidebarSetWidth: async () => {},
    sidebarPeek: async () => {},
    sidebarResize: async () => false,
    sidebarResizeGuide: async () => true,
  });
});

let projection = 100;
function project(request: PageRequestView | null = null) {
  const all = ["a", "b"].map((id) =>
    tabFixture({
      id,
      title: `Tab ${id}`,
      projection_revision: revision(projection + 1),
      ...(id === "a" && request ? { page_request: request, page_request_serial: 1 } : {}),
    }),
  );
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
  };
  emitNativeEvent("itemsChanged", items);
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
  await cleanup();
  tools.close();
  sidebar.holdShown(false);
  sidebar.setMode("default");
  notice.hiding = false;
  notice.prompt = null;
  surface.dispose();
  tabs.dispose();
  uiCommands.dispose();
  vi.clearAllMocks();
});

function rects(root: Element) {
  const box = (element: Element | null) => {
    const r = element!.getBoundingClientRect();
    return [r.x, r.y, r.width, r.height];
  };
  return {
    column: box(root.querySelector(".browser-sidebar")),
    field: box(root.querySelector(".address-field")),
    body: box(root.querySelector(".sidebar-mode-body")),
    firstTab: box(root.querySelector("[data-zephium-tab-label]")),
  };
}

const permission = {
  profile_id: "00000000000000000000000901",
  item_id: "00000000000000000000000902",
  request_id: "0000000000000007",
  origin: "https://a-very-long-subdomain-name.example-organisation-with-long-name.example",
  kinds: ["camera", "microphone"] as ("camera" | "microphone")[],
  rememberable: true,
  processing: false,
  in_sidebar: true,
  blocked_by_system: false,
};

for (const [rtl, label] of [
  [false, "left to right"],
  [true, "right to left"],
] as const) {
  test(`the hiding bar and a permission question lay over the tab list without moving it (${label})`, async () => {
    document.documentElement.dir = rtl ? "rtl" : "ltr";
    try {
      const screen = await render(Shell);
      await expect.element(screen.getByText("Tab a")).toBeVisible();
      const before = rects(screen.container);
      const layer = screen.container.querySelector<HTMLElement>("[data-notice-layer]")!;
      expect(layer.getBoundingClientRect().height).toBe(0);

      notice.hiding = true;
      await expect.element(screen.getByRole("status")).toBeVisible();
      expect(rects(screen.container)).toEqual(before);
      expect(layer.getBoundingClientRect().height).toBe(0);
      // It is drawn, over the list, not squeezed to nothing.
      const bar = screen.container.querySelector(".notice-layer-body")!.getBoundingClientRect();
      expect(bar.height).toBeGreaterThan(20);
      expect(bar.top).toBeLessThan(before.firstTab[1]! + before.firstTab[3]!);

      notice.prompt = permission;
      await expect.element(screen.getByRole("alertdialog")).toBeVisible();
      expect(rects(screen.container)).toEqual(before);

      notice.hiding = false;
      notice.prompt = null;
      await expect.element(screen.getByRole("alertdialog")).not.toBeInTheDocument();
      expect(rects(screen.container)).toEqual(before);
    } finally {
      document.documentElement.dir = "ltr";
    }
  });
}

test("the split prompt appears and leaves without moving the tab list", async () => {
  const screen = await render(Shell);
  await expect.element(screen.getByText("Tab a")).toBeVisible();
  const before = rects(screen.container);
  emitNativeEvent("uiCommand", "split.choose");
  await expect.element(screen.getByText("Choose a second tab for split view")).toBeVisible();
  expect(rects(screen.container)).toEqual(before);
});

test("a page request (sign-in with a long host) is laid over the list, not before it", async () => {
  const screen = await render(Shell);
  await expect.element(screen.getByText("Tab a")).toBeVisible();
  const before = rects(screen.container);
  project({
    kind: "http_auth",
    request: 7,
    host: "a-very-long-router-name-that-goes-on.internal.example-corporation.lan",
    insecure: true,
    proxy: false,
    retry: true,
  });
  await expect.element(screen.getByRole("alertdialog")).toBeVisible();
  expect(rects(screen.container)).toEqual(before);
  project();
  await expect.element(screen.getByRole("alertdialog")).not.toBeInTheDocument();
  expect(rects(screen.container)).toEqual(before);
});
