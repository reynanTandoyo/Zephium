import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { essentials, tabs } from "$domain/tabs";
import { revision, spaceFixture, tabFixture } from "$shared/testing/fixtures";
import { emitNativeEvent } from "$shared/testing/native-events";
import TabMenu from "../components/TabMenu.svelte";

const native = vi.hoisted(() => ({ tabMenuRun: vi.fn(), tabMenuPopup: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    tabMenuRun: native.tabMenuRun,
    tabMenuPopup: native.tabMenuPopup,
    tabsBootstrap: async () => {},
  });
});

beforeEach(() => {
  vi.clearAllMocks();
  native.tabMenuRun.mockResolvedValue({ accepted: true, operation_id: "tab-menu" });
  native.tabMenuPopup.mockResolvedValue(true);
});

afterEach(() => {
  essentials.closeEdit();
  tabs.dispose();
});

type Tab = ReturnType<typeof tabFixture>;

let seeded = 0;

/**
 * Seeds the open tabs with `active` in front (the first tab when not given).
 * `favorites` are the tabs that are Essentials; `incognito` opens a private window.
 */
async function seed(
  tabList: Tab[],
  active = tabList[0]!.id,
  { favorites = [], incognito = false }: { favorites?: string[]; incognito?: boolean } = {},
) {
  await tabs.init();
  // A newer revision each time: the store ignores a projection it has seen.
  seeded += 1;
  emitNativeEvent("itemsChanged", {
    projection_revision: revision(seeded),
    profile: { id: "p", name: "Personal", kind: incognito ? "incognito" : "default" },
    spaces: [spaceFixture("home", "Home")],
    active_space_id: "home",
    nodes: tabList.map((tab) => ({
      id: tab.id,
      parent_id: null,
      section: favorites.includes(tab.id) ? "favorites" : "today",
      kind: { type: "tab", tab_id: tab.id },
    })),
    tabs: tabList,
    active,
    split_group: null,
  });
}

test("openTabMenu opens the shared DOM menu with quick actions and runs tabMenuRun", async () => {
  const tab = tabFixture({ title: "Docs", url: "https://example.com" });
  await seed([tab]);
  const screen = await render(TabMenu);

  tabs.openTabMenu(tab.id, 120, 80);

  const menu = screen.getByRole("menu", { name: "Docs" });
  await expect.element(menu).toBeVisible();
  expect(native.tabMenuPopup).not.toHaveBeenCalled();

  const closeAction = screen.getByRole("menuitem", { name: "Close Tab", exact: true });
  await userEvent.click(closeAction);

  expect(native.tabMenuRun).toHaveBeenCalledExactlyOnceWith(tab.id, "close", null);
  await expect.element(menu).not.toBeInTheDocument();
});

test("Escape closes the open tab menu", async () => {
  const tab = tabFixture({ title: "Docs", url: "https://example.com" });
  await seed([tab]);
  const screen = await render(TabMenu);

  tabs.openTabMenu(tab.id, 120, 80);
  const menu = screen.getByRole("menu", { name: "Docs" });
  await expect.element(menu).toBeVisible();

  await userEvent.keyboard("{Escape}");
  await expect.element(menu).not.toBeInTheDocument();
});

test("a background tab offers Put tab to sleep and runs it", async () => {
  const front = tabFixture({ id: "front", title: "Front", url: "https://front.example/" });
  const hidden = tabFixture({ id: "hidden", title: "Hidden", url: "https://hidden.example/" });
  await seed([front, hidden], front.id);
  const screen = await render(TabMenu);

  tabs.openTabMenu(hidden.id, 120, 80);

  const sleep = screen.getByRole("menuitem", { name: "Put tab to sleep", exact: true });
  await expect.element(sleep).toBeVisible();
  await expect.element(sleep).not.toHaveAttribute("aria-disabled", "true");

  await userEvent.click(sleep);

  expect(native.tabMenuRun).toHaveBeenCalledExactlyOnceWith(hidden.id, "sleep", null);
});

test("the tab in front offers Put tab to sleep disabled", async () => {
  const front = tabFixture({ id: "front", title: "Front", url: "https://front.example/" });
  const hidden = tabFixture({ id: "hidden", title: "Hidden", url: "https://hidden.example/" });
  await seed([front, hidden], front.id);
  const screen = await render(TabMenu);

  tabs.openTabMenu(front.id, 120, 80);

  const sleep = screen.getByRole("menuitem", { name: "Put tab to sleep", exact: true });
  await expect.element(sleep).toHaveAttribute("aria-disabled", "true");

  // A disabled item must not select, even when a click reaches it.
  (sleep.element() as HTMLElement).click();
  expect(native.tabMenuRun).not.toHaveBeenCalled();
});

test("a frozen tab offers Put tab to sleep disabled", async () => {
  const front = tabFixture({ id: "front", title: "Front", url: "https://front.example/" });
  const frozen = tabFixture({
    id: "frozen",
    title: "Frozen",
    url: "https://frozen.example/",
    availability: { state: "frozen" },
  });
  await seed([front, frozen], front.id);
  const screen = await render(TabMenu);

  tabs.openTabMenu(frozen.id, 120, 80);

  const sleep = screen.getByRole("menuitem", { name: "Put tab to sleep", exact: true });
  await expect.element(sleep).toHaveAttribute("aria-disabled", "true");
});

const YOUTUBE = "https://www.youtube.com/";

test("Edit on an Essential opens its edit request and runs no native command", async () => {
  const tab = tabFixture({
    id: "yt",
    title: "A video",
    url: "https://www.youtube.com/watch?v=1",
    essential: { start_url: YOUTUBE, name: "Videos" },
  });
  await seed([tab], tab.id, { favorites: [tab.id] });
  const screen = await render(TabMenu);

  tabs.openTabMenu(tab.id, 120, 80);

  const edit = screen.getByRole("menuitem", { name: "Edit…", exact: true });
  await expect.element(edit).toBeVisible();
  await userEvent.click(edit);

  expect(essentials.editing()).toBe("yt");
  expect(native.tabMenuRun).not.toHaveBeenCalled();
});

test("an open tab's menu has no Edit", async () => {
  const tab = tabFixture({ id: "docs", title: "Docs", url: "https://example.com/" });
  await seed([tab]);
  const screen = await render(TabMenu);

  tabs.openTabMenu(tab.id, 120, 80);

  await expect
    .element(screen.getByRole("menuitem", { name: "Close Tab", exact: true }))
    .toBeVisible();
  await expect
    .element(screen.getByRole("menuitem", { name: "Edit…", exact: true }))
    .not.toBeInTheDocument();
});

test("a private window's Essential menu has no Edit", async () => {
  const tab = tabFixture({
    id: "yt",
    title: "A video",
    url: "https://www.youtube.com/watch?v=1",
    essential: { start_url: YOUTUBE, name: "Videos" },
  });
  await seed([tab], tab.id, { favorites: [tab.id], incognito: true });
  const screen = await render(TabMenu);

  tabs.openTabMenu(tab.id, 120, 80);

  await expect
    .element(screen.getByRole("menuitem", { name: "Remove from Essentials", exact: true }))
    .toBeVisible();
  await expect
    .element(screen.getByRole("menuitem", { name: "Edit…", exact: true }))
    .not.toBeInTheDocument();
});
