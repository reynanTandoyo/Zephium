import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { emitNativeEvent } from "$shared/testing/native-events";
import { tabFixture, revision } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import { preferences } from "$domain/preferences";
import { CAPTION_CONTROLS_WIDTH, CAPTION_HEIGHT } from "$shared/lib/caption";
import Shell from "../Shell.svelte";
import { preloadWorkStage } from "./work-stage";

// T-221 / DEC-023: the Windows window buttons cover the window's top right
// corner (32px tall, 138px wide) in every view. Each page the stage shows must
// start below them; nothing interactive or textual may sit in that rectangle.
vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
await preloadWorkStage();
vi.mock("$shared/ipc/bindings", async (original) => {
  const real = await original<typeof import("$shared/ipc/bindings")>();
  const answers: Record<string, unknown> = {
    pagePermissionCardHost: undefined,
    tabsBootstrap: undefined,
    mcpServerApprovals: [],
    mcpServerAgentTabs: [],
    sidebarSetHidden: undefined,
    settingGet: null,
    settingSet: { accepted: true, operation_id: null },
    runCommand: { accepted: true, operation_id: null },
    // Resources only answers that this host cannot measure; the page's own tests feed numbers.
    resourcesSample: { status: "unsupported" },
    resourcesStop: undefined,
    noteCall: { profile: "profile", response: { kind: "error", error: "unavailable" } },
    calendarAccounts: {
      status: "ok",
      data: [
        {
          id: "acc",
          kind: "caldav",
          name: "Work",
          server_url: "https://cal.example.com",
          username: "me",
        },
      ],
    },
    calendarCalendars: {
      status: "ok",
      data: [
        {
          id: "work",
          account_id: "acc",
          url: "u1",
          name: "Work",
          color: "#3366ff",
          read_only: false,
          visible: true,
        },
      ],
    },
    calendarEvents: { status: "ok", data: { occurrences: [], truncated: false } },
    calendarSync: { status: "ok", data: { outcomes: [] } },
    profilesGet: {
      status: "ok",
      data: { current: null, private: false, profiles: [], revision: 1 },
    },
  };
  const commands = new Proxy({} as typeof real.commands, {
    get(_target, key) {
      if (typeof key === "symbol" || key === "then") return undefined;
      // Anything a page asks for that this test does not model answers with an
      // empty list in the usual envelope, so the page draws its empty state.
      return async () =>
        key in answers ? answers[key] : { status: "ok" as const, data: [] as unknown[] };
    },
  });
  return { ...real, commands };
});

afterEach(() => {
  uiCommands.dispose();
  surface.dispose();
  tabs.dispose();
  preferences.dispose();
  vi.clearAllMocks();
});

/** The window buttons' rectangle for a window this wide, in client coordinates. */
const caption = () => ({
  left: window.innerWidth - CAPTION_CONTROLS_WIDTH,
  right: window.innerWidth,
  top: 0,
  bottom: CAPTION_HEIGHT,
});

const INTERACTIVE =
  'a[href], button, input, select, textarea, summary, [role="button"], [role="tab"], [role="link"], [role="menuitem"], [role="switch"], [role="checkbox"], [tabindex]:not([tabindex="-1"])';

const visible = (element: Element, box: DOMRect) => {
  if (box.width === 0 || box.height === 0) return false;
  const style = getComputedStyle(element);
  return style.visibility !== "hidden" && style.display !== "none" && style.opacity !== "0";
};

/** Every interactive element and every element with text of its own that sits in the corner. */
function inCorner(root: ParentNode): string[] {
  const zone = caption();
  const hits: string[] = [];
  for (const element of root.querySelectorAll("*")) {
    if (element.closest("[hidden], [inert], script, style, .sr-only")) continue;
    const textual = [...element.childNodes].some(
      (node) => node.nodeType === Node.TEXT_NODE && node.textContent!.trim() !== "",
    );
    if (!textual && !element.matches(INTERACTIVE)) continue;
    const box = element.getBoundingClientRect();
    if (!visible(element, box)) continue;
    if (
      box.right > zone.left &&
      box.left < zone.right &&
      box.bottom > zone.top &&
      box.top < zone.bottom
    ) {
      hits.push(
        `${element.tagName.toLowerCase()}.${String(element.getAttribute("class") ?? "").split(" ")[0]} "${(element.textContent ?? "").trim().slice(0, 24)}" ${Math.round(box.left)},${Math.round(box.top)} ${Math.round(box.width)}x${Math.round(box.height)}`,
      );
    }
  }
  return hits;
}

async function openShell(command: string | null) {
  await page.viewport(1400, 900);
  await surface.init();
  await tabs.init();
  const tab = tabFixture();
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(70),
    profile: { id: "profile", name: "Personal", kind: "default" },
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  });
  const screen = await render(Shell);
  if (command) emitNativeEvent("uiCommand", command);
  return screen;
}

// Each destination the stage can show, with a marker that proves the page drew
// (a boundary or a loading line would pass the rectangle test for nothing).
const VIEWS: { name: string; command: string; marker: string }[] = [
  { name: "Settings", command: "browser.settings", marker: ".settings-page-heading" },
  {
    name: "Extensions manager",
    command: "browser.extensions",
    marker: ".stage-page button, .stage-page h1",
  },
  { name: "Work", command: "browser.work", marker: "[data-work-stage-stub]" },
  { name: "Mail", command: "browser.mail", marker: ".stage-page section.page" },
  { name: "Calendar", command: "browser.calendar", marker: ".stage-page section.page" },
  { name: "History", command: "browser.history", marker: ".stage-page button, .stage-page h1" },
  { name: "Downloads", command: "browser.downloads", marker: ".stage-page button, .stage-page h1" },
  { name: "Tasks", command: "browser.tasks", marker: ".stage-page button, .stage-page h1" },
  { name: "Notes", command: "browser.notes", marker: ".stage-page button, .stage-page h1" },
  { name: "Time", command: "browser.time", marker: ".stage-page button, .stage-page h1" },
  {
    name: "Resources",
    command: "browser.resources",
    marker: ".stage-page button, .stage-page h1",
  },
];

// DEC-024: the New Tab takes the same inset as every other page, at a wide and a
// narrow window. These run first: they need a tab with no address and a stage
// that no earlier test has navigated.
for (const width of [1400, 700]) {
  test(`New Tab keeps the window buttons' corner clear at ${width}px`, async () => {
    await page.viewport(width, 900);
    await surface.init();
    await tabs.init();
    const fresh = tabFixture({ url: null, title: "", projection_revision: revision(70) });
    emitNativeEvent("itemsChanged", {
      projection_revision: revision(70),
      profile: { id: "profile", name: "Personal", kind: "default" },
      spaces: [],
      active_space_id: null,
      nodes: [],
      tabs: [fresh],
      active: fresh.id,
      split_group: null,
    });
    const screen = await render(Shell);
    await expect
      .poll(() => screen.container.querySelector("[data-zephium-new-tab] .content-pane"), {
        timeout: 8000,
      })
      .not.toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 400));
    const pane = screen.container.querySelector<HTMLElement>(
      "[data-zephium-new-tab] .content-pane",
    )!;
    expect(pane.getBoundingClientRect().top).toBeGreaterThanOrEqual(CAPTION_HEIGHT);
    expect(inCorner(document.body)).toEqual([]);
  });
}

for (const view of VIEWS) {
  test(`${view.name} keeps the Windows window buttons' corner clear`, async () => {
    const screen = await openShell(view.command);
    await expect
      .poll(() => screen.container.querySelector(view.marker), { timeout: 8000 })
      .not.toBeNull();
    // Let the page's own entrance and data settle before measuring.
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(
      screen.container.querySelector<HTMLElement>(".stage-page")!.getBoundingClientRect().top,
    ).toBeGreaterThanOrEqual(CAPTION_HEIGHT);
    expect(inCorner(document.body)).toEqual([]);
  });
}

test("Settings, seen at 1400x900 with the window buttons' rectangle drawn", async () => {
  const screen = await openShell("browser.settings");
  await expect
    .poll(() => screen.container.querySelector(".settings-page-heading"), { timeout: 8000 })
    .not.toBeNull();
  await new Promise((resolve) => setTimeout(resolve, 400));
  const zone = caption();
  const mark = document.createElement("div");
  mark.setAttribute("data-caption-mark", "");
  mark.style.cssText = `position:fixed;left:${zone.left}px;top:0;width:${CAPTION_CONTROLS_WIDTH}px;height:${CAPTION_HEIGHT}px;outline:2px solid #ff2d55;background:rgb(255 45 85 / 25%);z-index:99999;pointer-events:none`;
  document.body.append(mark);
  await page.screenshot({
    path: "../../../../../target/look/caption/settings-windows-1400x900.png",
  });
  mark.remove();
  expect(inCorner(document.body)).toEqual([]);
});

test("on Windows only the stage's top inset differs from elsewhere", async () => {
  const screen = await openShell("browser.settings");
  await expect
    .poll(() => screen.container.querySelector(".settings-page-heading"), { timeout: 8000 })
    .not.toBeNull();
  const stage = screen.container.querySelector<HTMLElement>(".internal-stage")!;
  expect(getComputedStyle(stage).paddingBlockStart).toBe(`${CAPTION_HEIGHT - 8}px`);
  // The page's entrance scales it for a moment; measure once it has settled.
  await expect
    .poll(() => screen.container.querySelector(".stage-page")!.getBoundingClientRect().top)
    .toBe(CAPTION_HEIGHT);
});
