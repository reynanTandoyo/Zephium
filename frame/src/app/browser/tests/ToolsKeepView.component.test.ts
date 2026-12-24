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

// T-741 (DEC-074): Ask Zephium, Notes, Tasks, Time, History, Downloads and
// Bookmarks opened from Calendar, Mail or Work, by the profile menu or by the
// tool's own command, open beside the current view and never switch it to Browse.
const native = vi.hoisted(() => ({
  run: vi.fn(async (_id: string) => {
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
    resourceCall: { profile: "profile", response: { kind: "error", error: "unavailable" } },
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
  await applyLanguage("en");
});

const settle = async (ms = 300) => {
  await tick();
  await new Promise((resolve) => setTimeout(resolve, ms));
};

async function openShell(command: string) {
  await page.viewport(1400, 900);
  await surface.init();
  await uiCommands.init();
  await tabs.init();
  await toolHost.init();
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

const MODES = [
  { name: "Mail", command: "browser.mail", page: "mail", marker: ".stage-page section.page" },
  {
    name: "Calendar",
    command: "browser.calendar",
    page: "calendar",
    marker: ".stage-page section.page",
  },
  { name: "Work", command: "browser.work", page: "work", marker: "[data-work-stage-stub]" },
] as const;

const TOOLS = [
  { kind: "ai", label: () => m.panel_ask_zephium() },
  { kind: "notes", label: () => m.panel_notes() },
  { kind: "tasks", label: () => m.panel_tasks() },
  { kind: "time", label: () => m.panel_time() },
  { kind: "history", label: () => m.menu_history() },
  { kind: "downloads", label: () => m.menu_downloads() },
  { kind: "bookmarks", label: () => m.tool_bookmarks() },
] as const;

/** The panel is in the document beside the view: a sheet over a mode, or Work's own Tasks. */
const sheet = (container: HTMLElement, kind: string) =>
  container.querySelector(`[data-ask-sheet][data-tool="${kind}"]`);

const leftForBrowse = () => native.run.mock.calls.some(([id]) => id === "browser.return");

async function inMode(view: (typeof MODES)[number]) {
  const screen = await openShell(view.command);
  await expect
    .poll(() => screen.container.querySelector(view.marker), { timeout: 8000 })
    .not.toBeNull();
  await settle(400);
  expect(surface.currentPage()).toBe(view.page);
  native.run.mockClear();
  return screen;
}

for (const view of MODES) {
  describe(view.name, () => {
    for (const tool of TOOLS) {
      // Work hides the profile menu (its own tools live on the canvas), so only
      // the command reaches a tool there.
      if (view.page !== "work")
        test(`${tool.kind}: the profile menu opens it and ${view.name} stays`, async () => {
          const screen = await inMode(view);
          const trigger = screen.container.querySelector<HTMLElement>(".shelf .case")!;
          await userEvent.click(trigger);
          await settle();
          // At rail width a row is a glyph named by its label; wider, it shows the name.
          const row = [...screen.container.querySelectorAll<HTMLElement>(".shelf-item")].find(
            (item) =>
              (item.getAttribute("aria-label") ?? item.textContent ?? "")
                .trim()
                .startsWith(tool.label()),
          );
          expect(row).not.toBeNull();
          await userEvent.click(row!);
          await expect
            .poll(() => sheet(screen.container, tool.kind), { timeout: 8000 })
            .not.toBeNull();
          await settle();
          expect(surface.currentPage()).toBe(view.page);
          expect(screen.container.querySelector(view.marker)).not.toBeNull();
          expect(toolHost.activeTool()).toBe(tool.kind);
          expect(leftForBrowse()).toBe(false);
        });
      test(`${tool.kind}: its command opens it and ${view.name} stays`, async () => {
        const screen = await inMode(view);
        const asked = vi.fn();
        window.addEventListener("zephium:work-tool", asked);
        try {
          emitNativeEvent("uiCommand", `tool.${tool.kind}`);
          flushSync();
          if (view.page === "work" && tool.kind === "tasks") {
            // Work keeps its own Tasks panel on the canvas.
            await expect.poll(() => asked.mock.calls.length, { timeout: 8000 }).toBe(1);
          } else {
            await expect
              .poll(() => sheet(screen.container, tool.kind), { timeout: 8000 })
              .not.toBeNull();
          }
          await settle();
          expect(surface.currentPage()).toBe(view.page);
          expect(screen.container.querySelector(view.marker)).not.toBeNull();
          expect(leftForBrowse()).toBe(false);
          if (!(view.page === "work" && tool.kind === "tasks")) {
            expect(toolHost.activeTool()).toBe(tool.kind);
            // The same command closes it again, still on the view.
            emitNativeEvent("uiCommand", `tool.${tool.kind}`);
            flushSync();
            await settle();
            expect(sheet(screen.container, tool.kind)).toBeNull();
            expect(surface.currentPage()).toBe(view.page);
          }
        } finally {
          window.removeEventListener("zephium:work-tool", asked);
        }
      });
    }
  });
}

// DEC-019: Alt+D in a mode still hands the window back to Browse; a tool open
// over it then stands in the column.
test("Alt+D with Tasks open over Mail still returns to Browse", async () => {
  const screen = await inMode(MODES[0]);
  emitNativeEvent("uiCommand", "tool.tasks");
  await expect.poll(() => sheet(screen.container, "tasks"), { timeout: 8000 }).not.toBeNull();
  native.run.mockClear();
  emitNativeEvent("uiCommand", "url.focus");
  flushSync();
  await expect.poll(() => native.run.mock.calls.map(([id]) => id)).toContain("browser.return");
  await settle();
  expect(surface.currentPage()).toBeNull();
});
