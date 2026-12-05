import "$styles/global.css";
import { afterEach, describe, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { flushSync, tick } from "svelte";
import * as sidebar from "$session/sidebar-mode.svelte";
import * as tools from "$session/tools.svelte";
import { surface } from "$domain/surface";
import { emitNativeEvent } from "$shared/testing/native-events";
import { applyLanguage } from "$shared/lib/locale.svelte";
import SidebarHost from "./SidebarHost.svelte";

// T-432: Ask is the one tool that survives a switch into a mode or Settings (T-298).
// The rail column must not change when it does; every other tool still closes.
vi.mock("$shared/platform", () => ({ IS_WINDOWS: false, IS_MAC: true }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    settingGet: async () => null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
    sidebarPeek: async () => {},
    sidebarSetWidth: async () => {},
    sidebarSetHidden: async () => {},
    sidebarResize: async () => false,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  });
});

afterEach(async () => {
  await cleanup();
  tools.close();
  surface.dispose();
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

const rect = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
};

async function settle(ms = 400) {
  await tick();
  await new Promise((resolve) => setTimeout(resolve, ms));
}

async function mount() {
  await page.viewport(1200, 800);
  await sidebar.init();
  await surface.init();
  const screen = await render(SidebarHost, {});
  await settle(100);
  return screen;
}

const railColumn = () => document.querySelector<HTMLElement>(".sidebar-browser-column")!;

async function goTo(destination: string) {
  emitNativeEvent("uiCommand", `browser.${destination}`);
  flushSync();
  await settle(500);
}

for (const theme of ["light", "dark"]) {
  for (const language of ["en", "de", "ru"] as const) {
    describe(`${theme} theme, ${language}`, () => {
      test.each(["mail", "calendar", "work"])(
        "Ask stays open and the rail does not move on entering %s",
        async (destination) => {
          document.documentElement.dataset.theme = theme;
          await applyLanguage(language);
          await mount();
          tools.open("ai");
          await settle();
          expect(tools.overPage()).toBe(false);
          await goTo(destination);
          expect(tools.activeTool()).toBe("ai");
          expect(tools.overPage()).toBe(true);
          const inMode = rect(railColumn());
          // Closing it again changes nothing in the rail.
          tools.close();
          await settle(300);
          expect(rect(railColumn())).toEqual(inMode);
        },
      );
    });
  }
}

test("the rail column keeps its place while Ask opens over a mode", async () => {
  await mount();
  await goTo("mail");
  const before = rect(railColumn());
  const aside = rect(document.querySelector(".browser-sidebar")!);
  tools.open("ai");
  await settle();
  expect(tools.overPage()).toBe(true);
  expect(rect(railColumn())).toEqual(before);
  expect(rect(document.querySelector(".browser-sidebar")!)).toEqual(aside);
  expect(document.querySelector(".sidebar-tool-panel")).toBeNull();
});

test("Notes opened in Browse still closes when a mode opens", async () => {
  await mount();
  tools.open("notes");
  await settle(100);
  await goTo("mail");
  expect(tools.activeTool()).toBeNull();
});

test("Ask returns to the column panel when the person goes back to Browse", async () => {
  await mount();
  await goTo("mail");
  tools.open("ai");
  await settle(100);
  expect(tools.overPage()).toBe(true);
  await goTo("return");
  expect(tools.activeTool()).toBe("ai");
  expect(tools.overPage()).toBe(false);
  expect(document.querySelector(".sidebar-tool-panel")).not.toBeNull();
});

test("Ask over Settings does not add a tool column", async () => {
  await mount();
  await goTo("settings");
  tools.open("ai");
  await settle(100);
  expect(tools.overPage()).toBe(true);
  expect(document.querySelector(".sidebar-tool-panel")).toBeNull();
});

test("keyboard use of the rail leaves Ask over a mode open", async () => {
  await mount();
  await goTo("mail");
  tools.open("ai");
  await settle(100);
  await userEvent.tab();
  const aside = document.querySelector<HTMLElement>(".browser-sidebar")!;
  expect(aside.contains(document.activeElement)).toBe(true);
  await userEvent.keyboard("{Escape}");
  // Escape in the rail never closes a sheet it does not own.
  expect(tools.activeTool()).toBe("ai");
});
