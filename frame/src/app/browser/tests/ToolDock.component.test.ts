import "$styles/global.css";
import { afterEach, describe, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { flushSync, tick } from "svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import { tabFixture, revision } from "$shared/testing/fixtures";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import { preferences } from "$domain/preferences";
import * as toolHost from "$session/tools.svelte";
import Shell from "../Shell.svelte";
import { preloadWorkStage } from "./work-stage";

// T-742 (DEC-075): a tool opened full page has a Side panel button in its page header that
// turns it back into the side panel and returns to the view that was open before Full mode.
const native = vi.hoisted(() => ({
  run: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
}));
vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
await preloadWorkStage();
vi.mock("$shared/ipc/bindings", async (original) => {
  const real = await original<typeof import("$shared/ipc/bindings")>();
  const { models } = await import("$shared/testing/work-models");
  const answers: Record<string, unknown> = {
    pagePermissionCardHost: undefined,
    tabsBootstrap: undefined,
    mcpServerApprovals: [],
    mcpServerAgentTabs: [],
    sidebarSetHidden: undefined,
    settingGet: null,
    settingSet: { accepted: true, operation_id: null },
    noteCall: { profile: "profile", response: { kind: "error", error: "unavailable" } },
    // Tasks lists through the resource call; this file checks where it lies, not what it lists.
    resourceCall: { profile: "profile", response: { kind: "error", error: "unavailable" } },
    // Resources only answers that this host cannot measure; the page's own tests feed numbers.
    resourcesSample: { status: "unsupported" },
    resourcesStop: undefined,
    workModels: models({ apps: { claude_code: "ready" }, lead: "claude-code/sonnet" }),
    calendarAccounts: { status: "ok", data: [] },
    calendarCalendars: { status: "ok", data: [] },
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
      if (key === "runCommand")
        // Native confirms a page change by announcing it, as the real host does.
        return async (id: string) => {
          const result = await native.run(id);
          if (id.startsWith("browser.")) emitNativeEvent("uiCommand", id);
          return result;
        };
      return async () =>
        key in answers ? answers[key] : { status: "ok" as const, data: [] as unknown[] };
    },
  });
  return { ...real, commands };
});

afterEach(async () => {
  toolHost.close();
  toolHost.dispose();
  await cleanup();
  uiCommands.dispose();
  surface.dispose();
  tabs.dispose();
  preferences.dispose();
  native.run.mockClear();
  await applyLanguage("en");
});

const settle = async (ms = 300) => {
  await tick();
  await new Promise((resolve) => setTimeout(resolve, ms));
};

/**
 * "app" starts the tools before the surface, as BrowserApp does, so the tools hear a page
 * announcement first (T-762); "surface" is the opposite order.
 */
type Order = "app" | "surface";
async function openShell(command: string | null, order: Order = "app") {
  await page.viewport(1400, 900);
  if (order === "app") {
    await toolHost.init();
    await surface.init();
  } else {
    await surface.init();
    await toolHost.init();
  }
  await uiCommands.init();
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
  if (command) {
    emitNativeEvent("uiCommand", command);
    flushSync();
  }
  return screen;
}

const sidePanelButton = (container: HTMLElement) =>
  container.querySelector<HTMLElement>(`[aria-label="${m.tool_dock_panel()}"]`);
const sheet = (container: HTMLElement, kind: string) =>
  container.querySelector(`[data-ask-sheet][data-tool="${kind}"]`);

describe("from Browse", () => {
  // Every tool with a Full mode button in its panel.
  for (const tool of ["downloads", "history", "notes", "tasks", "time", "resources"] as const) {
    test(`${tool}: the full page's Side panel button returns to Browse with the tool open`, async () => {
      const screen = await openShell(`browser.${tool}`);
      await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe(tool);
      await expect.poll(() => sidePanelButton(screen.container), { timeout: 8000 }).not.toBeNull();
      native.run.mockClear();
      await userEvent.click(sidePanelButton(screen.container)!);
      await expect.poll(() => toolHost.activeTool(), { timeout: 8000 }).toBe(tool);
      expect(surface.currentPage()).toBeNull();
      expect(toolHost.overPage()).toBe(false);
      expect(native.run.mock.calls.map(([id]) => id)).toContain("browser.return");
    });
  }
});

const MODES = [
  { name: "Mail", command: "browser.mail", page: "mail" },
  { name: "Calendar", command: "browser.calendar", page: "calendar" },
  { name: "Work", command: "browser.work", page: "work" },
] as const;

// T-762: BrowserApp starts the tools before the surface, so the tools hear a page
// announcement first, and the surface's flushSync runs pending effects before it records
// the page. Both orders must bring the tool back over the mode.
async function fullPageAndBack(view: (typeof MODES)[number], order: Order) {
  const screen = await openShell(view.command, order);
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe(view.page);
  await settle(400);
  emitNativeEvent("uiCommand", "tool.downloads");
  await expect.poll(() => sheet(screen.container, "downloads"), { timeout: 8000 }).not.toBeNull();
  // Full mode gives the window to the page, remembering the mode it was opened over.
  // The tool's own panel loads lazily inside the sheet.
  const fullButton = () =>
    sheet(screen.container, "downloads")?.querySelector<HTMLElement>(
      `[aria-label="${m.tool_open_full()}"]`,
    ) ?? null;
  await expect.poll(fullButton, { timeout: 8000 }).not.toBeNull();
  await userEvent.click(fullButton()!);
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe("downloads");
  expect(toolHost.activeTool()).toBeNull();
  await expect.poll(() => sidePanelButton(screen.container), { timeout: 8000 }).not.toBeNull();
  await userEvent.click(sidePanelButton(screen.container)!);
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe(view.page);
  await expect.poll(() => sheet(screen.container, "downloads"), { timeout: 8000 }).not.toBeNull();
  // It stays once the sidebar has seen the page settle.
  await settle(400);
  expect(sheet(screen.container, "downloads")).not.toBeNull();
  expect(toolHost.activeTool()).toBe("downloads");
  expect(toolHost.overPage()).toBe(true);
}

for (const view of MODES) {
  describe(view.name, () => {
    for (const order of ["app", "surface"] as const)
      test(`a tool taken to full page and back lies over ${view.name} again (${order} order)`, async () => {
        await fullPageAndBack(view, order);
      });
  });
}

// The case found in QA: Tasks from Calendar, in the order the app starts its listeners.
test("Tasks taken to full page from Calendar and back lies over Calendar again", async () => {
  const screen = await openShell("browser.calendar");
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe("calendar");
  await settle(400);
  emitNativeEvent("uiCommand", "tool.tasks");
  await expect.poll(() => sheet(screen.container, "tasks"), { timeout: 8000 }).not.toBeNull();
  // Full mode's page, as native announces it, then the Side panel button in its header.
  toolHost.close();
  emitNativeEvent("uiCommand", "browser.tasks");
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe("tasks");
  await expect.poll(() => sidePanelButton(screen.container), { timeout: 8000 }).not.toBeNull();
  await userEvent.click(sidePanelButton(screen.container)!);
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe("calendar");
  await expect.poll(() => sheet(screen.container, "tasks"), { timeout: 8000 }).not.toBeNull();
  await settle(400);
  expect(sheet(screen.container, "tasks")).not.toBeNull();
  expect(toolHost.activeTool()).toBe("tasks");
  expect(toolHost.overPage()).toBe(true);
});

// T-837: Resources opens as a side tool with a Full mode button, and its page has a Side panel button.
test("Resources: Full mode opens its page, and Side panel brings the panel back in Browse", async () => {
  const screen = await openShell(null);
  emitNativeEvent("uiCommand", "tool.resources");
  await expect.poll(() => toolHost.activeTool(), { timeout: 8000 }).toBe("resources");
  const full = () =>
    screen.container.querySelector<HTMLElement>(`[aria-label="${m.tool_open_full()}"]`);
  await expect.poll(full, { timeout: 8000 }).not.toBeNull();
  await userEvent.click(full()!);
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe("resources");
  expect(toolHost.activeTool()).toBeNull();
  await expect.poll(() => sidePanelButton(screen.container), { timeout: 8000 }).not.toBeNull();
  // The page has no Full mode of its own.
  expect(full()).toBeNull();
  await userEvent.click(sidePanelButton(screen.container)!);
  await expect.poll(() => toolHost.activeTool(), { timeout: 8000 }).toBe("resources");
  expect(surface.currentPage()).toBeNull();
});

// T-793 (DEC-088): Ask Zephium has a Full mode too, and its page a Side panel button.
const askPage = (container: HTMLElement) => container.querySelector("[data-assist-page]");
const askFull = (container: HTMLElement) =>
  container.querySelector<HTMLElement>(`[data-assist] [aria-label="${m.tool_open_full()}"]`);

test("Ask: Full mode opens it as a page, and Side panel brings the panel back in Browse", async () => {
  const screen = await openShell(null);
  emitNativeEvent("uiCommand", "tool.ai");
  await expect.poll(() => toolHost.activeTool(), { timeout: 8000 }).toBe("ai");
  await expect.poll(() => askFull(screen.container), { timeout: 8000 }).not.toBeNull();
  await userEvent.click(askFull(screen.container)!);
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe("ask");
  expect(toolHost.activeTool()).toBeNull();
  await expect.poll(() => askPage(screen.container), { timeout: 8000 }).not.toBeNull();
  // The page has no Full mode of its own.
  expect(askFull(screen.container)).toBeNull();
  await expect.poll(() => sidePanelButton(screen.container), { timeout: 8000 }).not.toBeNull();
  native.run.mockClear();
  await userEvent.click(sidePanelButton(screen.container)!);
  await expect.poll(() => toolHost.activeTool(), { timeout: 8000 }).toBe("ai");
  expect(surface.currentPage()).toBeNull();
  expect(toolHost.overPage()).toBe(false);
  expect(native.run.mock.calls.map(([id]) => id)).toContain("browser.return");
  await expect.poll(() => askPage(screen.container), { timeout: 8000 }).toBeNull();
});

test("Ask over Mail: Full mode opens its page, and Side panel lies it over Mail again", async () => {
  const screen = await openShell("browser.mail");
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe("mail");
  await settle(400);
  emitNativeEvent("uiCommand", "tool.ai");
  await expect.poll(() => sheet(screen.container, "ai"), { timeout: 8000 }).not.toBeNull();
  const full = () =>
    sheet(screen.container, "ai")?.querySelector<HTMLElement>(
      `[aria-label="${m.tool_open_full()}"]`,
    ) ?? null;
  await expect.poll(full, { timeout: 8000 }).not.toBeNull();
  await userEvent.click(full()!);
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe("ask");
  expect(toolHost.activeTool()).toBeNull();
  expect(sheet(screen.container, "ai")).toBeNull();
  await expect.poll(() => sidePanelButton(screen.container), { timeout: 8000 }).not.toBeNull();
  await userEvent.click(sidePanelButton(screen.container)!);
  await expect.poll(() => surface.currentPage(), { timeout: 8000 }).toBe("mail");
  await expect.poll(() => sheet(screen.container, "ai"), { timeout: 8000 }).not.toBeNull();
  await settle(400);
  expect(toolHost.activeTool()).toBe("ai");
  expect(toolHost.overPage()).toBe(true);
});

test("Ask's own shortcut on its full page brings the panel back in Browse", async () => {
  const screen = await openShell("browser.ask");
  await expect.poll(() => askPage(screen.container), { timeout: 8000 }).not.toBeNull();
  emitNativeEvent("uiCommand", "tool.ai");
  await expect.poll(() => toolHost.activeTool(), { timeout: 8000 }).toBe("ai");
  expect(surface.currentPage()).toBeNull();
});

test("a full page reached with no recorded view falls back to Browse", async () => {
  const screen = await openShell("browser.history");
  await expect.poll(() => sidePanelButton(screen.container), { timeout: 8000 }).not.toBeNull();
  await userEvent.click(sidePanelButton(screen.container)!);
  await expect.poll(() => toolHost.activeTool(), { timeout: 8000 }).toBe("history");
  expect(surface.currentPage()).toBeNull();
});
