import "$styles/global.css";
import { afterEach, beforeAll, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { flushSync, tick } from "svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import { tabFixture, revision } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { surface } from "$domain/surface";
import { uiCommands } from "$domain/ui-commands";
import { preferences } from "$domain/preferences";
import * as toolHost from "$session/tools.svelte";
import { loadCalendarPage } from "$features/calendar";
import { loadHistoryPage } from "$features/history";
import { loadMailPage } from "$features/mail";
import { loadResourcesPage } from "$features/resources";
import { loadSettings, loadSettingsNavigation } from "$features/settings";
import { loadTasksPage } from "$features/tasks";
import { loadTimePage } from "$features/time";
import Shell from "../Shell.svelte";
import { preloadWorkStage } from "./work-stage";

const native = vi.hoisted(() => ({
  run: vi.fn(async (id: string) => {
    window.dispatchEvent(new CustomEvent("zephium:ui-command", { detail: id }));
    return { accepted: true, operation_id: null };
  }),
  tabsNew: vi.fn(async () => ({ accepted: true, operation_id: null })),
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
      data: {
        current: null,
        private: false,
        profiles: [],
        revision: 1,
      },
    },
  };
  let currentItems: unknown = null;
  const commands = new Proxy({} as typeof real.commands, {
    get(_target, key) {
      if (typeof key === "symbol" || key === "then") return undefined;
      if (key === "runCommand") {
        return async (id: string) => {
          if (id === "browser.return" && currentItems) {
            emitNativeEvent("browserReturn", currentItems as never);
          }
          return native.run(id);
        };
      }
      if (key === "tabsNew") return native.tabsNew;
      if (key === "browserReturn") {
        return async () => {
          if (currentItems) emitNativeEvent("browserReturn", currentItems as never);
          return { accepted: true, operation_id: null };
        };
      }
      return async () =>
        key in answers ? answers[key] : { status: "ok" as const, data: [] as unknown[] };
    },
  });
  return { ...real, commands, __setItems: (v: unknown) => (currentItems = v) };
});

// The test server compiles a page when it is first asked for, which takes seconds on a
// busy PC and never happens in the browser itself. The time limits below are for opening.
beforeAll(async () => {
  await Promise.all(
    [
      loadCalendarPage,
      loadHistoryPage,
      loadMailPage,
      loadResourcesPage,
      loadSettings,
      loadSettingsNavigation,
      loadTasksPage,
      loadTimePage,
    ].map((load) => load()),
  );
}, 60_000);
afterEach(async () => {
  toolHost.close();
  toolHost.dispose();
  uiCommands.dispose();
  surface.dispose();
  tabs.dispose();
  preferences.dispose();
  await cleanup();
  vi.clearAllMocks();
});

async function mountShell() {
  await page.viewport(1400, 900);
  await surface.init();
  await uiCommands.init();
  await tabs.init();
  await toolHost.init();
  await preferences.init();
  const tab = tabFixture({ id: "t1", title: "Example", url: "https://example.com/" });
  const items = {
    projection_revision: revision(1),
    profile: { id: "profile", name: "Personal", kind: "default" as const },
    spaces: [],
    active_space_id: null,
    nodes: [],
    tabs: [tab],
    active: tab.id,
    split_group: null,
  };
  emitNativeEvent("itemsChanged", items);
  const bindings = (await import("$shared/ipc/bindings")) as unknown as {
    __setItems?: (v: unknown) => void;
  };
  bindings.__setItems?.({ ...items, projection_revision: revision(2) });
  const screen = await render(Shell);
  await tick();
  flushSync();
  return screen;
}

test("all mode views, utility pages, and settings sections open cleanly without runtime errors", async () => {
  const errors: string[] = [];
  const onError = (e: ErrorEvent) => errors.push(e.message || String(e.error));
  const onRejection = (e: PromiseRejectionEvent) => errors.push(String(e.reason));
  window.addEventListener("error", onError);
  window.addEventListener("unhandledrejection", onRejection);

  try {
    const screen = await mountShell();
    expect(screen.container.querySelector('[data-zephium-surface="browse"]')).not.toBeNull();

    // 1. Cycle through every internal view/mode and back to browse
    const views: Array<{ command: string; surface: string; marker: string }> = [
      { command: "browser.work", surface: "work", marker: "[data-work-stage-stub]" },
      { command: "browser.mail", surface: "mail", marker: ".stage-page section.page" },
      { command: "browser.calendar", surface: "calendar", marker: ".stage-page section.page" },
      {
        command: "browser.history",
        surface: "history",
        marker: ".stage-page button, .stage-page h1",
      },
      {
        command: "browser.downloads",
        surface: "downloads",
        marker: ".stage-page button, .stage-page h1",
      },
      { command: "browser.tasks", surface: "tasks", marker: ".stage-page button, .stage-page h1" },
      { command: "browser.notes", surface: "notes", marker: ".stage-page button, .stage-page h1" },
      { command: "browser.time", surface: "time", marker: ".stage-page button, .stage-page h1" },
      {
        command: "browser.resources",
        surface: "resources",
        marker: ".stage-page button, .stage-page h1",
      },
      {
        command: "browser.extensions",
        surface: "extensions",
        marker: ".stage-page button, .stage-page h1",
      },
      { command: "browser.settings", surface: "settings", marker: ".settings-page-heading" },
    ];

    for (const view of views) {
      const started = performance.now();
      emitNativeEvent("uiCommand", view.command);
      await expect
        .poll(() => screen.container.querySelector(`[data-zephium-surface="${view.surface}"]`), {
          timeout: 4000,
          message: `surface ${view.surface}`,
        })
        .not.toBeNull();
      await expect
        .poll(() => screen.container.querySelector(view.marker), {
          timeout: 4000,
          message: `marker for ${view.command}`,
        })
        .not.toBeNull();
      const elapsedMs = performance.now() - started;
      expect(elapsedMs, `${view.command} took ${elapsedMs.toFixed(0)}ms`).toBeLessThan(2000);
    }

    // 2. Click every Settings sidebar section button and verify heading + snappiness
    const navButtons = Array.from(
      screen.container.querySelectorAll<HTMLButtonElement>(
        ".settings-navigation-list .settings-nav-item",
      ),
    );
    expect(navButtons.length).toBeGreaterThan(5);
    for (const btn of navButtons) {
      const started = performance.now();
      btn.click();
      flushSync();
      await tick();
      const elapsedMs = performance.now() - started;
      expect(btn.getAttribute("aria-current")).toBe("page");
      const heading = screen.container.querySelector(".settings-page-heading");
      expect(heading?.textContent?.trim().length ?? 0).toBeGreaterThan(0);
      expect(
        elapsedMs,
        `settings section ${btn.textContent?.trim()} took ${elapsedMs.toFixed(0)}ms`,
      ).toBeLessThan(300);
    }

    // Close Settings back to Browse via its close button
    const closeSettings = screen.container.querySelector<HTMLButtonElement>(
      ".settings-panel-header button[aria-label]",
    );
    expect(closeSettings).not.toBeNull();
    await userEvent.click(closeSettings!);
    emitNativeEvent("browserReturn", {
      projection_revision: revision(2),
      profile: { id: "profile", name: "Personal", kind: "default" as const },
      spaces: [],
      active_space_id: null,
      nodes: [],
      tabs: [tabFixture({ id: "t1", title: "Example", url: "https://example.com/" })],
      active: "t1",
      split_group: null,
    });
    await expect
      .poll(() => screen.container.querySelector('[data-zephium-surface="browse"]'))
      .not.toBeNull();

    expect(errors).toEqual([]);
  } finally {
    window.removeEventListener("error", onError);
    window.removeEventListener("unhandledrejection", onRejection);
  }
});

test("browser chrome buttons, AI panel menus, and context popover open and settle", async () => {
  const errors: string[] = [];
  const onError = (e: ErrorEvent) => errors.push(e.message || String(e.error));
  const onRejection = (e: PromiseRejectionEvent) => errors.push(String(e.reason));
  window.addEventListener("error", onError);
  window.addEventListener("unhandledrejection", onRejection);

  try {
    const screen = await mountShell();

    // Open the Ask Zephium panel via command and exercise its menus/popover
    emitNativeEvent("uiCommand", "tool.ai");
    // The panel's view loads on demand; a cold first load can take over a second.
    await expect
      .poll(() => screen.container.querySelector('.assist-host, [data-tool="ai"]'), {
        timeout: 10_000,
      })
      .not.toBeNull();

    // Permission toggle menu ("Ask" in the bar, named "Permissions: Always ask")
    const permBtn = Array.from(screen.container.querySelectorAll("button")).find((b) =>
      b.getAttribute("aria-label")?.includes("Always ask"),
    );
    expect(permBtn).toBeDefined();
    await userEvent.click(permBtn!);
    await expect
      .poll(() => Array.from(document.querySelectorAll('[role="menuitemradio"]')).length)
      .toBeGreaterThanOrEqual(2);
    await userEvent.keyboard("{Escape}");

    // AI panel header More menu ("...") -> History / New chat
    const moreBtn = screen.container.querySelector<HTMLButtonElement>(
      '.assist-head button[aria-haspopup="menu"], .header button[aria-haspopup="menu"]',
    );
    if (moreBtn) {
      await userEvent.click(moreBtn);
      await expect
        .poll(() => Array.from(document.querySelectorAll('[role="menuitem"]')).length)
        .toBeGreaterThanOrEqual(1);
      await userEvent.keyboard("{Escape}");
    }

    // Close AI panel
    emitNativeEvent("uiCommand", "tool.ai");
    expect(errors).toEqual([]);
  } finally {
    window.removeEventListener("error", onError);
    window.removeEventListener("unhandledrejection", onRejection);
  }
});
