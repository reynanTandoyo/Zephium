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

// T-433: in Mail, Calendar, Work and Settings the Ask panel is a sheet over the
// start of the stage. The page beneath keeps its box (DEC-022).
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
    runCommand: { accepted: true, operation_id: null },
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
      return async () =>
        key in answers ? answers[key] : { status: "ok" as const, data: [] as unknown[] };
    },
  });
  return { ...real, commands };
});

afterEach(async () => {
  toolHost.close();
  await cleanup();
  uiCommands.dispose();
  surface.dispose();
  tabs.dispose();
  preferences.dispose();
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

async function openShell(command: string) {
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
  emitNativeEvent("uiCommand", command);
  flushSync();
  return screen;
}

const VIEWS = [
  { name: "Mail", command: "browser.mail", marker: ".stage-page section.page" },
  { name: "Calendar", command: "browser.calendar", marker: ".stage-page section.page" },
  { name: "Work", command: "browser.work", marker: "[data-work-stage-stub]" },
  { name: "Settings", command: "browser.settings", marker: ".settings-page-heading" },
];

const measure = (container: HTMLElement) => ({
  column: rect(container.querySelector(".stage-column")!),
  stage: rect(container.querySelector(".internal-stage")!),
  pageBox: rect(container.querySelector(".stage-page")!),
  sidebar: rect(container.querySelector(".browser-sidebar")!),
});

async function drawn(view: (typeof VIEWS)[number]) {
  const screen = await openShell(view.command);
  await expect
    .poll(() => screen.container.querySelector(view.marker), { timeout: 8000 })
    .not.toBeNull();
  await settle(500);
  return screen;
}

for (const theme of ["light", "dark"]) {
  for (const language of ["en", "de", "ru"] as const) {
    describe(`${theme}, ${language}`, () => {
      for (const view of VIEWS) {
        test(`${view.name}: the sheet lies over the page and nothing under it moves`, async () => {
          document.documentElement.dataset.theme = theme;
          await applyLanguage(language);
          const screen = await drawn(view);
          const before = measure(screen.container);
          toolHost.open("ai");
          await expect
            .poll(() => screen.container.querySelector("[data-ask-sheet]"), { timeout: 8000 })
            .not.toBeNull();
          await expect
            .poll(() => screen.container.querySelector("[data-ask-sheet] textarea"), {
              timeout: 8000,
            })
            .not.toBeNull();
          await settle(500);
          expect(toolHost.overPage()).toBe(true);
          expect(measure(screen.container)).toEqual(before);
          const sheet = rect(screen.container.querySelector("[data-ask-sheet]")!);
          const column = before.column;
          expect(sheet.x).toBeCloseTo(column.x, 0);
          expect(sheet.width).toBeCloseTo(372, 0);
          expect(sheet.x + sheet.width).toBeLessThanOrEqual(column.x + column.width + 0.5);
          expect(sheet.y).toBeGreaterThanOrEqual(column.y);
          expect(sheet.y + sheet.height).toBeLessThanOrEqual(column.y + column.height + 0.5);
          // The composer has the keyboard.
          const sheetEl = screen.container.querySelector<HTMLElement>("[data-ask-sheet]")!;
          expect(sheetEl.contains(document.activeElement)).toBe(true);
          toolHost.close();
          await settle(300);
          expect(screen.container.querySelector("[data-ask-sheet]")).toBeNull();
          expect(measure(screen.container)).toEqual(before);
        });
      }
    });
  }
}

test("closing returns focus to the control that asked for the panel", async () => {
  const screen = await drawn(VIEWS[0]!);
  const asker = screen.container.querySelector<HTMLElement>(".browser-sidebar button")!;
  asker.focus();
  expect(document.activeElement).toBe(asker);
  toolHost.open("ai");
  await expect
    .poll(() => screen.container.querySelector("[data-ask-sheet] textarea"), { timeout: 8000 })
    .not.toBeNull();
  await settle(200);
  expect(document.activeElement).not.toBe(asker);
  toolHost.close();
  await settle(200);
  expect(document.activeElement).toBe(asker);
});

test("Escape closes the sheet from the keyboard", async () => {
  const screen = await drawn(VIEWS[0]!);
  toolHost.open("ai");
  await expect
    .poll(() => screen.container.querySelector("[data-ask-sheet] textarea"), { timeout: 8000 })
    .not.toBeNull();
  await settle(200);
  await userEvent.keyboard("{Escape}");
  await settle(300);
  expect(screen.container.querySelector("[data-ask-sheet]")).toBeNull();
  expect(toolHost.activeTool()).toBeNull();
});

test("the sheet is not shown in Browse (the tool column is)", async () => {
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
  toolHost.open("ai");
  await settle(400);
  expect(toolHost.overPage()).toBe(false);
  expect(screen.container.querySelector("[data-ask-sheet]")).toBeNull();
  await userEvent.keyboard("{Tab}");
});
