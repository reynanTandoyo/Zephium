import "$styles/global.css";
import { afterEach, describe, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { flushSync, tick } from "svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import { tabFixture, revision } from "$shared/testing/fixtures";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import { preferences } from "$domain/preferences";
import * as toolHost from "$session/tools.svelte";
import Shell from "../Shell.svelte";
import { preloadWorkStage } from "./work-stage";

// T-434: the person opens Ask with its command (tool.ai) in every place the
// browser has: Mail, Calendar, Work, Settings, a New Tab and a PDF tab. The
// page never changes; the panel appears and the same command closes it.
// A PDF is a Browse tab (the page stays null), as is the New Tab.
const native = vi.hoisted(() => ({
  run: vi.fn(async (_id: string) => {
    // Native confirms a request to leave a page with the same event it sends.
    if (_id === "browser.return")
      window.dispatchEvent(new CustomEvent("zephium:ui-command", { detail: "browser.return" }));
    return { accepted: true, operation_id: null };
  }),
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
      if (key === "runCommand") return native.run;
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
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

const rect = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
};
const settle = async (ms = 400) => {
  await tick();
  await new Promise((resolve) => setTimeout(resolve, ms));
};

async function openShell(options: { command?: string; url?: string | null }) {
  await page.viewport(1400, 900);
  await surface.init();
  await uiCommands.init();
  await tabs.init();
  await toolHost.init();
  const tab =
    options.url === undefined
      ? tabFixture()
      : tabFixture({ url: options.url, title: "", projection_revision: revision(70) });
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
  if (options.command) {
    emitNativeEvent("uiCommand", options.command);
    flushSync();
  }
  return screen;
}

const PAGES = [
  { name: "Mail", command: "browser.mail", marker: ".stage-page section.page", sheet: true },
  {
    name: "Calendar",
    command: "browser.calendar",
    marker: ".stage-page section.page",
    sheet: true,
  },
  { name: "Work", command: "browser.work", marker: "[data-work-stage-stub]", sheet: true },
  { name: "Settings", command: "browser.settings", marker: ".settings-page-heading", sheet: true },
];
const BROWSE = [
  { name: "New Tab", url: null as string | null },
  { name: "PDF tab", url: "https://example.com/files/report.pdf" },
];

const panelShown = (container: HTMLElement) =>
  container.querySelector("[data-ask-sheet] textarea, .sidebar-tool-panel textarea");
const rail = (container: HTMLElement) => rect(container.querySelector(".sidebar-browser-column")!);

for (const theme of ["light", "dark"]) {
  for (const language of ["de", "ru"] as const) {
    describe(`${theme}, ${language}`, () => {
      for (const view of PAGES) {
        test(`${view.name}: tool.ai opens in place, the page and rail stay, the same command closes`, async () => {
          document.documentElement.dataset.theme = theme;
          await applyLanguage(language);
          const screen = await openShell({ command: view.command });
          await expect
            .poll(() => screen.container.querySelector(view.marker), { timeout: 8000 })
            .not.toBeNull();
          await settle(500);
          const current = surface.currentPage();
          const stage = rect(screen.container.querySelector(".internal-stage")!);
          const railBefore = rail(screen.container);
          emitNativeEvent("uiCommand", "tool.ai");
          await expect.poll(() => panelShown(screen.container), { timeout: 8000 }).not.toBeNull();
          await settle(400);
          expect(surface.currentPage()).toBe(current);
          expect(rect(screen.container.querySelector(".internal-stage")!)).toEqual(stage);
          expect(rail(screen.container)).toEqual(railBefore);
          // The composer has focus.
          expect(document.activeElement?.tagName).toBe("TEXTAREA");
          emitNativeEvent("uiCommand", "tool.ai");
          await settle(400);
          expect(panelShown(screen.container)).toBeNull();
          expect(surface.currentPage()).toBe(current);
          expect(rect(screen.container.querySelector(".internal-stage")!)).toEqual(stage);
          expect(rail(screen.container)).toEqual(railBefore);
        });
      }
      for (const view of BROWSE) {
        test(`${view.name}: tool.ai opens the tool column, nothing leaves the tab, the same command closes`, async () => {
          document.documentElement.dataset.theme = theme;
          await applyLanguage(language);
          const screen = await openShell({ url: view.url });
          await settle(600);
          expect(surface.currentPage()).toBeNull();
          emitNativeEvent("uiCommand", "tool.ai");
          await expect.poll(() => panelShown(screen.container), { timeout: 8000 }).not.toBeNull();
          await settle(400);
          expect(surface.currentPage()).toBeNull();
          expect(toolHost.overPage()).toBe(false);
          expect(screen.container.querySelector("[data-ask-sheet]")).toBeNull();
          expect(document.activeElement?.tagName).toBe("TEXTAREA");
          emitNativeEvent("uiCommand", "tool.ai");
          await settle(400);
          expect(panelShown(screen.container)).toBeNull();
          expect(surface.currentPage()).toBeNull();
        });
      }
    });
  }
}

// DEC-019: Alt+D in a mode hands the window back to Browse and asks again for the
// address field. The panel is not closed by it: it turns back into the column panel.
for (const view of PAGES.filter((entry) => entry.name !== "Settings")) {
  test(`${view.name}: Alt+D with Ask open still returns to Browse and asks for the address`, async () => {
    const screen = await openShell({ command: view.command });
    await expect
      .poll(() => screen.container.querySelector(view.marker), { timeout: 8000 })
      .not.toBeNull();
    await settle(500);
    emitNativeEvent("uiCommand", "tool.ai");
    await expect.poll(() => panelShown(screen.container), { timeout: 8000 }).not.toBeNull();
    native.run.mockClear();
    emitNativeEvent("uiCommand", "url.focus");
    flushSync();
    await expect.poll(() => native.run.mock.calls.map(([id]) => id)).toContain("browser.return");
    // The shell then asks again for the field.
    await expect.poll(() => native.run.mock.calls.map(([id]) => id)).toContain("url.focus");
    await settle(400);
    expect(surface.currentPage()).toBeNull();
    // Ask stays open, now beside the rail.
    expect(toolHost.activeTool()).toBe("ai");
    expect(toolHost.overPage()).toBe(false);
    expect(screen.container.querySelector("[data-ask-sheet]")).toBeNull();
  });
}

test("keyboard only: the command opens the panel and Escape closes it", async () => {
  const screen = await openShell({ command: "browser.mail" });
  await expect
    .poll(() => screen.container.querySelector(".stage-page section.page"), { timeout: 8000 })
    .not.toBeNull();
  await settle(500);
  emitNativeEvent("uiCommand", "tool.ai");
  await expect.poll(() => panelShown(screen.container), { timeout: 8000 }).not.toBeNull();
  await settle(300);
  await userEvent.keyboard("{Escape}");
  await settle(400);
  expect(panelShown(screen.container)).toBeNull();
  expect(surface.currentPage()).toBe("mail");
});
