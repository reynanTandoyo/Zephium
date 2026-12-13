import { afterEach, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { emitNativeEvent } from "$shared/testing/native-events";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { tabs } from "$domain/tabs";
import { uiCommands } from "$domain/ui-commands";
import { surface } from "$domain/surface";
import * as sidebar from "$session/sidebar-mode.svelte";
import TabRail from "../components/TabRail.svelte";
import * as requests from "../lib/space-requests.svelte";
import { RAIL_TABS_FOLD_KEY, railTabsFold } from "../lib/rail-tabs-fold.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const ok = async () => ({ accepted: true, operation_id: null });
  return mockBindings({
    tabsBootstrap: async () => {},
    tabsOpen: ok,
    sidebarSetHidden: async () => {},
    sidebarPeek: async () => {},
    sidebarSetWidth: async () => {},
    settingSet: ok,
    settingGet: async () => null,
    spacesStep: ok,
    spacesSwitch: ok,
    keymapEntries: async () => [],
  });
});

afterEach(() => {
  if (railTabsFold.folded) railTabsFold.toggle();
  globalThis.localStorage?.removeItem(RAIL_TABS_FOLD_KEY);
  sidebar.setMode("default");
  tabs.dispose();
  uiCommands.dispose();
  surface.dispose();
  requests.take();
});

async function rail(foldable: boolean) {
  await page.viewport(420, 700);
  await tabs.init();
  await uiCommands.init();
  const open = [tabFixture({ id: "a", title: "Alpha" })];
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(7),
    profile: { id: "p", name: "Personal", kind: "default" },
    spaces: [spaceFixture("home", "Home"), spaceFixture("studio", "Studio")],
    active_space_id: "home",
    nodes: [{ id: "a", parent_id: null, section: "today", kind: { type: "tab", tab_id: "a" } }],
    tabs: open,
    active: "a",
    split_group: null,
  });
  sidebar.setMode("compact");
  const screen = await render(TabRail, { entries: open, onSelect: () => {}, foldable });
  // The rail is a flex column in the real sidebar; give it a height here.
  screen.container.style.cssText = "display:flex;flex-direction:column;block-size:480px";
  return screen;
}

const box = (element: Element) => {
  const { top, left, width, height } = element.getBoundingClientRect();
  return { top, left, width, height };
};

test("Hide tabs folds the tab icons in place and the choice is kept", async () => {
  const screen = await rail(true);
  const stage = screen.container.querySelector<HTMLElement>(".rail-stage")!;
  const button = screen.container.querySelector<HTMLElement>(".rail-spaces")!;
  expect(getComputedStyle(stage).visibility).toBe("visible");
  const stageBox = box(stage);
  const buttonBox = box(button);

  await screen.getByRole("button", { name: "Spaces — Home" }).click();
  await screen.getByRole("menuitem", { name: "Hide tabs" }).click();

  expect(getComputedStyle(stage).visibility).toBe("hidden");
  expect(stage.inert).toBe(true);
  expect(box(stage)).toEqual(stageBox);
  expect(box(button)).toEqual(buttonBox);
  expect(globalThis.localStorage.getItem(RAIL_TABS_FOLD_KEY)).toBe("folded");
});

test("the stack then offers Show tabs, which restores the tab icons", async () => {
  const screen = await rail(true);
  const stage = screen.container.querySelector<HTMLElement>(".rail-stage")!;
  await screen.getByRole("button", { name: "Spaces — Home" }).click();
  await screen.getByRole("menuitem", { name: "Hide tabs" }).click();
  await screen.getByRole("button", { name: "Spaces — Home" }).click();
  await screen.getByRole("menuitem", { name: "Show tabs" }).click();
  expect(getComputedStyle(stage).visibility).toBe("visible");
  expect(stage.inert).toBe(false);
  expect(globalThis.localStorage.getItem(RAIL_TABS_FOLD_KEY)).toBe("shown");
});

test("without foldable there is no Hide tabs row and the tabs show even when folded is stored", async () => {
  globalThis.localStorage.setItem(RAIL_TABS_FOLD_KEY, "folded");
  if (!railTabsFold.folded) railTabsFold.toggle();
  const screen = await rail(false);
  const stage = screen.container.querySelector<HTMLElement>(".rail-stage")!;
  await screen.getByRole("button", { name: "Spaces — Home" }).click();
  await expect.element(screen.getByRole("menuitem", { name: "Studio" })).toBeVisible();
  expect(screen.getByRole("menuitem", { name: "Hide tabs" }).query()).toBeNull();
  expect(screen.getByRole("menuitem", { name: "Show tabs" }).query()).toBeNull();
  expect(getComputedStyle(stage).visibility).toBe("visible");
  expect(stage.inert).toBe(false);
});
