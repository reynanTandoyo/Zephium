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

vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
vi.mock("$features/tools", () => ({ loadToolSlot: () => import("./SplitToolStub.svelte") }));
vi.mock("$features/notes", () => ({ loadNotesPage: () => import("./StageStub.svelte") }));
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
function project() {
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
  surface.dispose();
  tabs.dispose();
  uiCommands.dispose();
  vi.clearAllMocks();
});

/** Properties named by a keyframes rule, from the loaded stylesheets. */
function keyframeProperties(name: string): Set<string> {
  const found = new Set<string>();
  const walk = (rules: CSSRuleList) => {
    for (const rule of rules) {
      if (rule instanceof CSSKeyframesRule && rule.name === name) {
        for (const frame of rule.cssRules) {
          const style = (frame as CSSKeyframeRule).style;
          for (let at = 0; at < style.length; at++) found.add(style.item(at));
        }
      } else if ("cssRules" in rule) walk((rule as CSSGroupingRule).cssRules);
    }
  };
  for (const sheet of document.styleSheets) {
    try {
      walk(sheet.cssRules);
    } catch {
      // A cross-origin sheet cannot be read; none is loaded here.
    }
  }
  return found;
}

test("page and sidebar-panel entrances only fade: no keyframe moves or scales a container", () => {
  for (const name of ["stage-fade", "sidebar-sheet-in", "sidebar-panel-in"]) {
    const used = keyframeProperties(name);
    expect(used.size, name).toBeGreaterThan(0);
    expect(
      [...used].filter((property) =>
        /translate|scale|transform|width|height|margin/u.test(property),
      ),
    ).toEqual([]);
  }
});

test("the stage page and the tool panel keep their rectangles from the first frame", async () => {
  tools.open("notes");
  const screen = await render(Shell);
  const rect = (selector: string) => {
    const element = screen.container.querySelector(selector);
    if (!element) return null;
    const r = element.getBoundingClientRect();
    return [r.x, r.y, r.width, r.height];
  };
  await expect.poll(() => rect(".sidebar-tool-panel")).not.toBeNull();
  const first = { panel: rect(".sidebar-tool-panel"), stage: rect(".stage-page") };
  // Let the 200ms entrances finish, then compare.
  await new Promise((done) => setTimeout(done, 400));
  expect({ panel: rect(".sidebar-tool-panel"), stage: rect(".stage-page") }).toEqual(first);
});
